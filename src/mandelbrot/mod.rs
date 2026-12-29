//! Draws the Mandelbrot set, reusing as much of the previous image as possible.

mod kernel;

use bevy::math::{DVec2, UVec2};
use kernel::{Kernel, LANES};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use std::ops::Range;

const BYTES_PER_PIXEL: usize = 4;
const BLACK: [u8; BYTES_PER_PIXEL] = [0, 0, 0, 255];

/// Number of escape iterations covered by one cycle of the palette.
const PALETTE_PERIOD: f32 = 32.;

/// How far off a whole number of pixels a pan can be while still reusing the image, in pixels.
const PAN_TOLERANCE: f64 = 0.1;

/// The part of the complex plane to draw, and how much detail to draw it in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Point at the center of the image. The imaginary part increases downwards.
    pub center: DVec2,
    /// Distance between pixels.
    pub scale: f64,
    /// Maximum iterations. Points that take this many or more to escape are black.
    pub depth: u32,
}

/// Draws views to an image, keeping what is needed to update the image when the view changes.
pub struct Renderer {
    kernel: Kernel,
    rows: Vec<Row>,
    drawn: Option<Drawn>,
}

/// Value of z for each pixel in a row after iterating it to the drawn depth.
///
/// It is NaN if the pixel is finished: it has either escaped, or is known to never escape.
#[derive(Clone)]
struct Row {
    zx: Vec<f64>,
    zy: Vec<f64>,
}

/// What the image currently shows.
#[derive(Clone, Copy)]
struct Drawn {
    size: UVec2,
    grid: Grid,
    depth: u32,
}

/// Maps pixels to points.
///
/// Panning only changes `offset`, so a pixel that moves keeps the exact same point.
#[derive(Clone, Copy)]
struct Grid {
    origin: DVec2,
    scale: f64,
    offset: [i64; 2],
}

impl Default for Renderer {
    fn default() -> Self {
        Self {
            kernel: Kernel::fastest(),
            rows: Vec::new(),
            drawn: None,
        }
    }
}

impl Renderer {
    /// Draws `view` to `pixels`, which holds RGBA rows and must still contain the previous drawing.
    pub fn draw(&mut self, pixels: &mut [u8], size: UVec2, view: View) {
        let [width, height] = size.to_array().map(|length| length as usize);
        assert_eq!(
            pixels.len(),
            width * height * BYTES_PER_PIXEL,
            "image does not match its size"
        );
        if pixels.is_empty() {
            self.drawn = None;
            return;
        }

        let origin = view.center - view.scale * size.as_dvec2() / 2.;
        let reusable = self
            .drawn
            .filter(|drawn| {
                drawn.size == size && drawn.grid.scale == view.scale && drawn.depth <= view.depth
            })
            .and_then(|drawn| Some((drawn, drawn.grid.shift_to(origin, size)?)));

        let grid = match reusable {
            Some((drawn, shift)) => {
                let [dx, dy] = shift;
                let mut grid = drawn.grid;
                grid.offset = [grid.offset[0] + dx as i64, grid.offset[1] + dy as i64];
                if shift != [0, 0] {
                    self.pan(pixels, width, &grid, shift, drawn.depth);
                }
                if drawn.depth < view.depth {
                    let kernel = self.kernel;
                    self.for_each_row(pixels, width, |j, row, pixels| {
                        row.iterate(kernel, pixels, &grid, j, 0..width, drawn.depth..view.depth);
                    });
                }
                grid
            }
            None => {
                let grid = Grid {
                    origin,
                    scale: view.scale,
                    offset: [0, 0],
                };
                self.rows.resize(
                    height,
                    Row {
                        zx: Vec::new(),
                        zy: Vec::new(),
                    },
                );
                let kernel = self.kernel;
                self.for_each_row(pixels, width, |j, row, pixels| {
                    row.zx.resize(width, 0.);
                    row.zy.resize(width, 0.);
                    row.draw(kernel, pixels, &grid, j, 0..width, view.depth);
                });
                grid
            }
        };
        self.drawn = Some(Drawn {
            size,
            grid,
            depth: view.depth,
        });
    }

    /// Moves the image so that pixel `[dx, dy]` becomes the first, and draws the pixels that come into view.
    fn pan(
        &mut self,
        pixels: &mut [u8],
        width: usize,
        grid: &Grid,
        [dx, dy]: [isize; 2],
        depth: u32,
    ) {
        let height = self.rows.len();
        let rows = dy.unsigned_abs();
        let bytes = rows * width * BYTES_PER_PIXEL;
        let new_rows = if dy >= 0 {
            self.rows.rotate_left(rows);
            pixels.copy_within(bytes.., 0);
            height - rows..height
        } else {
            self.rows.rotate_right(rows);
            pixels.copy_within(..pixels.len() - bytes, bytes);
            0..rows
        };

        let columns = dx.unsigned_abs();
        let kernel = self.kernel;
        self.for_each_row(pixels, width, |j, row, pixels| {
            let new_columns = if new_rows.contains(&j) {
                0..width
            } else {
                shift(&mut row.zx, dx);
                shift(&mut row.zy, dx);
                shift(pixels, dx * BYTES_PER_PIXEL as isize);
                if dx >= 0 {
                    width - columns..width
                } else {
                    0..columns
                }
            };
            row.draw(kernel, pixels, grid, j, new_columns, depth);
        });
    }

    /// Calls `f` with the index, state, and pixels of each row, in parallel where threads are available.
    fn for_each_row(
        &mut self,
        pixels: &mut [u8],
        width: usize,
        f: impl Fn(usize, &mut Row, &mut [u8]) + Sync,
    ) {
        let row_bytes = width * BYTES_PER_PIXEL;
        #[cfg(not(target_arch = "wasm32"))]
        let rows = self
            .rows
            .par_iter_mut()
            .zip(pixels.par_chunks_exact_mut(row_bytes));
        #[cfg(target_arch = "wasm32")]
        let rows = self.rows.iter_mut().zip(pixels.chunks_exact_mut(row_bytes));
        rows.enumerate()
            .for_each(|(j, (row, pixels))| f(j, row, pixels));
    }
}

/// Moves items `by` places towards the start, or towards the end if negative.
fn shift<T: Copy>(items: &mut [T], by: isize) {
    let distance = by.unsigned_abs();
    if by >= 0 {
        items.copy_within(distance.., 0);
    } else {
        items.copy_within(..items.len() - distance, distance);
    }
}

impl Row {
    /// Draws the pixels in `columns` from scratch.
    fn draw(
        &mut self,
        kernel: Kernel,
        pixels: &mut [u8],
        grid: &Grid,
        j: usize,
        columns: Range<usize>,
        depth: u32,
    ) {
        let y = grid.y(j);
        for i in columns.clone() {
            let z = if is_in_largest_regions(grid.x(i), y) {
                f64::NAN
            } else {
                0.
            };
            (self.zx[i], self.zy[i]) = (z, z);
        }
        pixels[columns.start * BYTES_PER_PIXEL..columns.end * BYTES_PER_PIXEL]
            .as_chunks_mut()
            .0
            .fill(BLACK);
        self.iterate(kernel, pixels, grid, j, columns, 0..depth);
    }

    /// Continues iterating the unfinished pixels in `columns`, and colors the ones that escape.
    fn iterate(
        &mut self,
        kernel: Kernel,
        pixels: &mut [u8],
        grid: &Grid,
        j: usize,
        columns: Range<usize>,
        depth: Range<u32>,
    ) {
        let cy = [grid.y(j); LANES];
        let iterations = depth.end - depth.start;

        for start in columns.clone().step_by(LANES) {
            let block = start..columns.end.min(start + LANES);
            let len = block.len();
            let (block_zx, block_zy) = (&mut self.zx[block.clone()], &mut self.zy[block.clone()]);
            if block_zx.iter().all(|zx| zx.is_nan()) {
                continue;
            }

            // Unused lanes are treated as finished pixels
            let (mut zx, mut zy) = ([f64::NAN; LANES], [f64::NAN; LANES]);
            zx[..len].copy_from_slice(block_zx);
            zy[..len].copy_from_slice(block_zy);
            let cx = std::array::from_fn(|lane| grid.x(start + lane));
            let counts = kernel.iterate(&cx, &cy, &mut zx, &mut zy, iterations);

            for (lane, i) in block.enumerate() {
                let count = counts[lane] as u32;
                if !zx[lane].is_nan() && count < iterations {
                    let escape_count = smooth_escape_count(
                        cx[lane],
                        cy[lane],
                        zx[lane],
                        zy[lane],
                        depth.start + count,
                    );
                    let color = palette(escape_count / PALETTE_PERIOD);
                    pixels[i * BYTES_PER_PIXEL..][..BYTES_PER_PIXEL].copy_from_slice(&color);
                    zx[lane] = f64::NAN;
                }
            }
            block_zx.copy_from_slice(&zx[..len]);
            block_zy.copy_from_slice(&zy[..len]);
        }
    }
}

impl Grid {
    #[inline]
    fn x(&self, i: usize) -> f64 {
        self.origin.x + (self.offset[0] + i as i64) as f64 * self.scale
    }

    #[inline]
    fn y(&self, j: usize) -> f64 {
        self.origin.y + (self.offset[1] + j as i64) as f64 * self.scale
    }

    /// Pixels to pan by to put the first pixel at `origin`, or `None` if the image can't be reused.
    fn shift_to(&self, origin: DVec2, size: UVec2) -> Option<[isize; 2]> {
        let offset = (origin - self.origin) / self.scale;
        let rounded = offset.round();
        // How far the panned image would be from where it should be. This is written so NaN gives `None`.
        let is_close = (offset - rounded)
            .abs()
            .cmple(DVec2::splat(PAN_TOLERANCE))
            .all();

        let shift = rounded - DVec2::new(self.offset[0] as f64, self.offset[1] as f64);
        let overlaps = shift.abs().cmplt(size.as_dvec2()).all();
        (is_close && overlaps).then_some([shift.x as isize, shift.y as isize])
    }
}

/// Whether the point is in the main cardioid or the circle to its left, the two largest regions of the set.
#[inline]
fn is_in_largest_regions(x: f64, y: f64) -> bool {
    let y2 = y * y;
    let from_cusp = x - 0.25;
    let q = from_cusp * from_cusp + y2;
    let in_cardioid = q * (q + from_cusp) <= 0.25 * y2;
    let in_circle = (x + 1.) * (x + 1.) + y2 <= 0.0625;
    in_cardioid || in_circle
}

/// Fractional number of iterations before the point escapes, given its z after it escaped at `iteration`.
///
/// This doesn't depend on the maximum iterations, so neither does the color of a point.
#[inline]
fn smooth_escape_count(cx: f64, cy: f64, mut zx: f64, mut zy: f64, mut iteration: u32) -> f32 {
    let mut zx2 = zx * zx;
    let mut zy2 = zy * zy;

    // The fractional part is only accurate far from the origin, so iterate a little further.
    for _ in 0..8 {
        if zx2 + zy2 > 65536.0 {
            break;
        }
        zy = 2.0 * zx * zy + cy;
        zx = zx2 - zy2 + cx;

        zx2 = zx * zx;
        zy2 = zy * zy;

        iteration += 1;
    }

    // An escaping |z| roughly squares every iteration, so log2(log2(|z|)) grows by one each time.
    let log_abs_z = ((zx2 + zy2) as f32).log2() / 2.;
    // Points very far from the origin would otherwise be negative.
    (iteration as f32 + 1. - log_abs_z.log2()).max(0.)
}

/// Cyclic gradient that repeats every time `t` increases by one: dark blue, light blue, cream, orange, brown.
#[inline]
fn palette(t: f32) -> [u8; BYTES_PER_PIXEL] {
    let channel =
        |offset: f32| (255. * (0.5 - 0.5 * ((t + offset) * std::f32::consts::TAU).cos())) as u8;
    [channel(0.), channel(0.1), channel(0.2), 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: UVec2 = UVec2::new(75, 50);
    /// The whole set. The scale is a power of two so that panning is exact.
    const WHOLE: View = View {
        center: DVec2::new(-0.5, 0.),
        scale: 1. / 32.,
        depth: 60,
    };
    /// Close to the limit of what f64 can represent, next to a tiny copy of the set.
    const DEEP: View = View {
        center: DVec2::new(-0.7452688451562822, 0.11302793325192702),
        scale: 4e-13,
        depth: 600,
    };

    /// The color of a point, computed in the simplest way possible.
    fn reference_color(cx: f64, cy: f64, depth: u32) -> [u8; 4] {
        let (mut zx, mut zy) = (0., 0.);
        for iteration in 0..depth {
            if zx * zx + zy * zy > 4. {
                return palette(smooth_escape_count(cx, cy, zx, zy, iteration) / PALETTE_PERIOD);
            }
            (zx, zy) = (zx * zx - zy * zy + cx, 2. * zx * zy + cy);
        }
        BLACK
    }

    struct Canvas {
        renderer: Renderer,
        pixels: Vec<u8>,
    }

    impl Canvas {
        fn new(kernel: Kernel) -> Self {
            let renderer = Renderer {
                kernel,
                ..Default::default()
            };
            Self {
                renderer,
                pixels: vec![0; SIZE.element_product() as usize * 4],
            }
        }

        fn draw(&mut self, view: View) {
            self.renderer.draw(&mut self.pixels, SIZE, view);
        }

        fn offset(&self) -> [i64; 2] {
            self.renderer.drawn.unwrap().grid.offset
        }

        /// Checks every pixel, and that the pixels are where the view says they should be.
        fn assert_shows(&self, view: View) {
            let grid = self.renderer.drawn.unwrap().grid;
            let origin = view.center - view.scale * SIZE.as_dvec2() / 2.;
            let error = (DVec2::new(grid.x(0), grid.y(0)) - origin)
                .abs()
                .max_element()
                / view.scale;
            // Coordinates are below 1, where f64 has steps of half of EPSILON
            let rounding = f64::EPSILON / 2. / view.scale;
            assert!(
                error <= PAN_TOLERANCE + rounding,
                "the image is off by {error} pixels"
            );

            for (i, pixel) in self.pixels.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (i % SIZE.x as usize, i / SIZE.x as usize);
                assert_eq!(
                    *pixel,
                    reference_color(grid.x(x), grid.y(y), view.depth),
                    "pixel {x}, {y}"
                );
            }
        }
    }

    fn for_each_kernel_and_view(test: impl Fn(Canvas, View)) {
        for kernel in Kernel::supported() {
            for view in [WHOLE, DEEP] {
                test(Canvas::new(kernel), view);
            }
        }
    }

    #[test]
    fn test_views_contain_black_and_colored_pixels() {
        for_each_kernel_and_view(|mut canvas, view| {
            canvas.draw(view);
            let black = canvas
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| **pixel == BLACK)
                .count();
            assert!(
                (50..3000).contains(&black),
                "{black} black pixels in {view:?}"
            );
        });
    }

    #[test]
    fn drawing_from_scratch() {
        for_each_kernel_and_view(|mut canvas, view| {
            canvas.draw(view);
            canvas.assert_shows(view);
        });
    }

    #[test]
    fn zooming() {
        for_each_kernel_and_view(|mut canvas, mut view| {
            canvas.draw(view);
            view.scale *= 0.8;
            canvas.draw(view);
            canvas.assert_shows(view);
        });
    }

    #[test]
    fn panning_reuses_the_image() {
        for_each_kernel_and_view(|mut canvas, mut view| {
            canvas.draw(view);
            for (dx, dy) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, 1),
                (40, -3),
                (-74, 49),
            ] {
                let before = canvas.offset();
                view.center += DVec2::new(dx as f64, dy as f64) * view.scale;
                canvas.draw(view);
                assert_eq!(canvas.offset(), [before[0] + dx, before[1] + dy]);
                canvas.assert_shows(view);
            }
        });
    }

    #[test]
    fn panning_out_of_the_image_redraws_it() {
        for_each_kernel_and_view(|mut canvas, mut view| {
            canvas.draw(view);
            view.center.x += SIZE.x as f64 * view.scale;
            canvas.draw(view);
            assert_eq!(canvas.offset(), [0, 0]);
            canvas.assert_shows(view);
        });
    }

    #[test]
    fn panning_by_part_of_a_pixel_redraws_the_image() {
        for_each_kernel_and_view(|mut canvas, mut view| {
            canvas.draw(view);
            view.center.x += 1.5 * view.scale;
            canvas.draw(view);
            assert_eq!(canvas.offset(), [0, 0]);
            canvas.assert_shows(view);
        });
    }

    #[test]
    fn rounding_errors_do_not_accumulate_when_panning() {
        for kernel in Kernel::supported() {
            let mut canvas = Canvas::new(kernel);
            // Here adding the scale to the center has a noticeable rounding error
            let mut view = View {
                scale: 1e-15,
                ..DEEP
            };
            for _ in 0..200 {
                canvas.draw(view);
                view.center.x += view.scale;
            }
            canvas.draw(view);
            canvas.assert_shows(view);
        }
    }

    #[test]
    fn changing_the_depth() {
        for_each_kernel_and_view(|mut canvas, mut view| {
            for change in [-30, 1, 1, 20, -1, 5] {
                view.depth = view.depth.strict_add_signed(change);
                canvas.draw(view);
                canvas.assert_shows(view);
            }
        });
    }

    #[test]
    fn panning_and_increasing_the_depth_together() {
        for_each_kernel_and_view(|mut canvas, mut view| {
            canvas.draw(view);
            for _ in 0..3 {
                view.center += DVec2::new(-2., 1.) * view.scale;
                view.depth += 3;
                canvas.draw(view);
                canvas.assert_shows(view);
            }
        });
    }

    #[test]
    fn changing_the_size() {
        let mut renderer = Renderer::default();
        for (width, height) in [(75, 50), (20, 60), (0, 10), (1, 1), (100, 3)] {
            let size = UVec2::new(width, height);
            let mut pixels = vec![0; size.element_product() as usize * 4];
            renderer.draw(&mut pixels, size, WHOLE);
            let mut expected = vec![0; pixels.len()];
            Renderer::default().draw(&mut expected, size, WHOLE);
            assert_eq!(pixels, expected);
        }
    }

    #[test]
    fn largest_regions_only_contain_points_in_the_set() {
        for (x, y) in [(0., 0.), (-0.5, 0.3), (0.249, 0.), (-1., 0.2), (-1.249, 0.)] {
            assert!(is_in_largest_regions(x, y));
            assert_eq!(reference_color(x, y, 2000), BLACK);
        }
        for (x, y) in [(0.26, 0.), (-1.3, 0.), (-0.75, 0.05), (0.4, 0.4)] {
            assert!(!is_in_largest_regions(x, y));
        }
    }

    #[test]
    fn colors_change_smoothly() {
        // From just outside the set to well past where points escape immediately
        let colors: Vec<_> = (0..30_000)
            .map(|i| reference_color(0.3 + i as f64 * 0.0001, 0., 500))
            .collect();
        for pair in colors.windows(2) {
            let step = pair[0]
                .iter()
                .zip(pair[1])
                .map(|(a, b)| a.abs_diff(b))
                .max()
                .unwrap();
            assert!(step <= 4, "{pair:?}");
        }
    }

    #[test]
    fn extremely_distant_points_have_the_first_palette_color() {
        for distance in [1e100, 1e200, f64::MAX] {
            assert_eq!(reference_color(distance, distance, 500), palette(0.));
        }
    }
}
