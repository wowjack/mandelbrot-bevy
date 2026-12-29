//! The inner loop that iterates points, with versions for the vector instructions of x86-64 CPUs.

#![allow(
    unsafe_code,
    reason = "vector instructions need unsafe; the rest of the crate denies it"
)]

/// Number of points iterated at once. This is several vectors, as one alone would spend most of
/// its time waiting for the result of the previous instruction.
pub const LANES: usize = 32;

pub type Lanes = [f64; LANES];

/// Points are only checked for all having escaped once every this many iterations.
#[cfg(target_arch = "x86_64")]
const CHECK_INTERVAL: u32 = 8;

/// An implementation of [`Kernel::iterate`]. All of them give identical results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kernel(Implementation);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Implementation {
    Scalar,
    // Only constructed by `Kernel::supported`, which checks that the CPU has the instructions.
    #[cfg(target_arch = "x86_64")]
    Avx2,
    #[cfg(target_arch = "x86_64")]
    Avx512,
}

impl Kernel {
    /// The kernels this CPU can run, from slowest to fastest.
    pub fn supported() -> Vec<Self> {
        #[allow(unused_mut, reason = "only x86-64 has more than one kernel")]
        let mut kernels = vec![Self(Implementation::Scalar)];
        #[cfg(target_arch = "x86_64")]
        {
            if is_x86_feature_detected!("avx2") {
                kernels.push(Self(Implementation::Avx2));
            }
            if is_x86_feature_detected!("avx512f") {
                kernels.push(Self(Implementation::Avx512));
            }
        }
        kernels
    }

    pub fn fastest() -> Self {
        Self::supported()
            .pop()
            .expect("the scalar kernel is always supported")
    }

    /// Applies z = z² + c to each point until it escapes, at most `iterations` times.
    ///
    /// Returns the number of iterations applied to each point. A point with NaN for z is left as is.
    #[inline]
    pub fn iterate(
        self,
        cx: &Lanes,
        cy: &Lanes,
        zx: &mut Lanes,
        zy: &mut Lanes,
        iterations: u32,
    ) -> Lanes {
        match self.0 {
            Implementation::Scalar => iterate_scalar(cx, cy, zx, zy, iterations),
            // SAFETY: `supported` only returns these kernels if the CPU has the instructions.
            #[cfg(target_arch = "x86_64")]
            Implementation::Avx2 => unsafe { x86::iterate_avx2(cx, cy, zx, zy, iterations) },
            #[cfg(target_arch = "x86_64")]
            Implementation::Avx512 => unsafe { x86::iterate_avx512(cx, cy, zx, zy, iterations) },
        }
    }
}

fn iterate_scalar(
    cx: &Lanes,
    cy: &Lanes,
    zx: &mut Lanes,
    zy: &mut Lanes,
    iterations: u32,
) -> Lanes {
    std::array::from_fn(|i| {
        let (mut x, mut y) = (zx[i], zy[i]);
        let (mut x2, mut y2) = (x * x, y * y);
        let mut count = 0;
        while x2 + y2 <= 4. && count < iterations {
            y = 2. * x * y + cy[i];
            x = x2 - y2 + cx[i];
            x2 = x * x;
            y2 = y * y;
            count += 1;
        }
        (zx[i], zy[i]) = (x, y);
        f64::from(count)
    })
}

#[cfg(target_arch = "x86_64")]
mod x86 {
    use super::{CHECK_INTERVAL, LANES, Lanes};
    use std::arch::x86_64::*;

    /// Defines a kernel using one size of vector.
    ///
    /// `not_escaped` compares a vector with 4, `select` picks the second value where the mask is
    /// set, and `any` tells whether any of the mask is set.
    macro_rules! define_kernel {
        (
            $name:ident, $feature:literal, $vector:ty, $width:literal,
            load: $load:ident, store: $store:ident, splat: $splat:ident,
            add: $add:ident, sub: $sub:ident, mul: $mul:ident,
            not_escaped: $not_escaped:expr, select: $select:expr, any: $any:expr $(,)?
        ) => {
            #[target_feature(enable = $feature)]
            pub fn $name(
                cx: &Lanes,
                cy: &Lanes,
                zx: &mut Lanes,
                zy: &mut Lanes,
                iterations: u32,
            ) -> Lanes {
                const VECTORS: usize = LANES / $width;

                #[target_feature(enable = $feature)]
                fn load(lanes: &Lanes) -> [$vector; VECTORS] {
                    let mut vectors = [$splat(0.); VECTORS];
                    for (vector, values) in vectors.iter_mut().zip(lanes.as_chunks::<$width>().0) {
                        // SAFETY: `values` is exactly one vector long, and may be unaligned.
                        *vector = unsafe { $load(values.as_ptr()) };
                    }
                    vectors
                }

                #[target_feature(enable = $feature)]
                fn store(vectors: [$vector; VECTORS], lanes: &mut Lanes) {
                    for (vector, values) in
                        vectors.into_iter().zip(lanes.as_chunks_mut::<$width>().0)
                    {
                        // SAFETY: `values` is exactly one vector long, and may be unaligned.
                        unsafe { $store(values.as_mut_ptr(), vector) };
                    }
                }

                let (cx, cy) = (load(cx), load(cy));
                let (mut x, mut y) = (load(zx), load(zy));
                let mut counts = [$splat(0.); VECTORS];
                let (zero, one, four) = ($splat(0.), $splat(1.), $splat(4.));

                let mut remaining = iterations;
                while remaining > 0 {
                    let steps = remaining.min(CHECK_INTERVAL);
                    let mut any_left = false;
                    for step in 1..=steps {
                        for i in 0..VECTORS {
                            let x2 = $mul(x[i], x[i]);
                            let y2 = $mul(y[i], y[i]);
                            let xy = $mul(x[i], y[i]);
                            let mask = $not_escaped($add(x2, y2), four);
                            x[i] = $select(mask, x[i], $add($sub(x2, y2), cx[i]));
                            y[i] = $select(mask, y[i], $add($add(xy, xy), cy[i]));
                            counts[i] = $add(counts[i], $select(mask, zero, one));
                            if step == steps {
                                any_left |= $any(mask);
                            }
                        }
                    }
                    if !any_left {
                        break;
                    }
                    remaining -= steps;
                }

                store(x, zx);
                store(y, zy);
                let mut result = [0.; LANES];
                store(counts, &mut result);
                result
            }
        };
    }

    define_kernel!(
        iterate_avx2, "avx2", __m256d, 4,
        load: _mm256_loadu_pd, store: _mm256_storeu_pd, splat: _mm256_set1_pd,
        add: _mm256_add_pd, sub: _mm256_sub_pd, mul: _mm256_mul_pd,
        not_escaped: _mm256_cmp_pd::<_CMP_LE_OQ>,
        select: |mask, a, b| _mm256_blendv_pd(a, b, mask),
        any: |mask| _mm256_movemask_pd(mask) != 0,
    );

    define_kernel!(
        iterate_avx512, "avx512f", __m512d, 8,
        load: _mm512_loadu_pd, store: _mm512_storeu_pd, splat: _mm512_set1_pd,
        add: _mm512_add_pd, sub: _mm512_sub_pd, mul: _mm512_mul_pd,
        not_escaped: _mm512_cmp_pd_mask::<_CMP_LE_OQ>,
        select: |mask, a, b| _mm512_mask_blend_pd(mask, a, b),
        any: |mask| mask != 0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_kernels_give_identical_results() {
        // A line through the edge of the set, so that lanes escape at different times
        let cx: Lanes = std::array::from_fn(|i| -0.7453 + i as f64 * 1e-4);
        let cy = [0.1127; LANES];
        for iterations in [0, 1, 7, 8, 9, 500] {
            let run = |kernel: Kernel| {
                let (mut zx, mut zy) = ([0.; LANES], [0.; LANES]);
                zx[5] = f64::NAN;
                let first = kernel.iterate(&cx, &cy, &mut zx, &mut zy, iterations);
                let second = kernel.iterate(&cx, &cy, &mut zx, &mut zy, 100);
                [first, second, zx, zy].map(|lanes| lanes.map(f64::to_bits))
            };
            let expected = run(Kernel(Implementation::Scalar));
            for kernel in Kernel::supported() {
                assert_eq!(
                    run(kernel),
                    expected,
                    "{kernel:?} with {iterations} iterations"
                );
            }
        }
    }
}
