use bevy::asset::RenderAssetUsages;
use bevy::dev_tools::fps_overlay::FpsOverlayPlugin;
use bevy::math::DVec2;
use bevy::{prelude::*};
use bevy::render::render_resource::*;
use bevy::window::{PrimaryWindow, WindowResized};

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, FpsOverlayPlugin::default()))
        .add_systems(Startup, init)
        .add_systems(Update, (window_resized, handle_keys, update_cursor_text, update_depth_text))
        .add_observer(handle_scroll)
        .add_observer(handle_redraw)
        .run();
}



#[derive(Component)]
struct MandelbrotRender {
    pub image_handle: Handle<Image>,
    pub depth: u32,
    pub scale: f64,
    pub center: DVec2
}

fn init(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
) {
    commands.spawn(Camera2d);

    let size = Extent3d {
        width: 800,
        height: 600,
        depth_or_array_layers: 1,
    };

    let image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[255, 0, 0, 255], // RGBA
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );

    let handle = images.add(image);

    commands.spawn((
        Sprite::from_image(handle.clone()),
        Transform::from_scale(Vec3::splat(1.)),
        MandelbrotRender {
            image_handle: handle,
            depth: 10,
            scale: 0.01,
            center: DVec2::new(0., 0.)
        }
    ));

    commands.trigger(RedrawEvent);


    commands.spawn(Node {
        width: Val::Percent(100.),
        flex_direction: FlexDirection::RowReverse,
        column_gap: Val::Px(50.),
        padding: UiRect::axes(Val::Px(20.), Val::Px(5.)),
        ..default()
    }).with_children(|builder| {
        builder.spawn(CursorText);
        builder.spawn(DepthText);
    });
}


#[derive(Component)]
#[require(Node, TextFont = TextFont::from_font_size(FontSize::Px(20.)), Text = Text::new("CURSOR POS: "))]
struct CursorText;

fn update_cursor_text(
    mut text_query: Query<&mut Text, With<CursorText>>,
    window_query: Query<&Window>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
    surface_query: Query<&MandelbrotRender>
) {
    let Ok((camera, gtrans)) = camera_query.single() else { return };

    for mut text in text_query.iter_mut() {
        let Ok(surface) = surface_query.single() else { return };
        let Ok(window) = window_query.single() else { return };
        let Some(cursor_pos) = window.cursor_position() else { return };
        let Ok(world_pos) = camera.viewport_to_world_2d(gtrans, cursor_pos) else { return };
        let image_pos = world_pos.as_dvec2() * surface.scale + surface.center * DVec2::new(1., -1.);
        text.0 = format!("CURSOR POS: {:.5} {:.5}", image_pos.x, image_pos.y);
    }
}

#[derive(Component)]
#[require(Node, TextFont = TextFont::from_font_size(FontSize::Px(20.)), Text = Text::new("MAX ITERATIONS: "))]
struct DepthText;

fn update_depth_text(
    mut text_query: Query<&mut Text, With<DepthText>>,
    surface_query: Query<&MandelbrotRender>
) {
    for mut text in text_query.iter_mut() {
        let Ok(surface) = surface_query.single() else { return };
        text.0 = format!("MAX ITERATIONS: {}", surface.depth);
    }
}



fn window_resized(
    mut messages: MessageReader<WindowResized>,
    mut surface_query: Query<(&mut MandelbrotRender, &mut Sprite)>,
    mut assets: ResMut<Assets<Image>>,
    mut commands: Commands
) {
    for message in messages.read() {
        let Ok((mut surface, mut sprite)) = surface_query.single_mut() else { continue };
        let Some(mut img) = assets.remove(surface.image_handle.id()) else { continue };

        img.resize(Extent3d { width: message.width as u32, height: message.height as u32, depth_or_array_layers: 1 } );

        // Resizing allocates a new GPU texture, but a sprite's material only binds the texture once.
        // A new handle gives the sprite a new material, otherwise it would keep showing the old texture.
        let handle = assets.add(img);
        sprite.image = handle.clone();
        surface.image_handle = handle;

        commands.trigger(RedrawEvent);
    }
}

#[expect(dead_code, reason = "drag to pan is disabled; add it as an observer in main to enable it")]
fn handle_drag(
    on: On<PointerDrag>,
    mut surface_query: Query<&mut MandelbrotRender>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
    mut commands: Commands
) {
    let Ok((camera, camera_gtrans)) = camera_query.single() else { return };
    let Ok(delta_pos) = camera.viewport_to_world_2d(camera_gtrans, on.delta) else { return };
    let Ok(zero_pos) = camera.viewport_to_world_2d(camera_gtrans, Vec2::ZERO) else { return };
    let delta = delta_pos - zero_pos;
    
    let Ok(mut surface) = surface_query.single_mut() else { return };
    let scale = surface.scale;
    surface.center.x -= delta.x as f64 * scale;
    surface.center.y += delta.y as f64 * scale;

    commands.trigger(RedrawEvent);
}

fn handle_scroll(
    on: On<PointerScroll>,
    mut surface_query: Query<&mut MandelbrotRender>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
    mut commands: Commands
) {
    let Ok(window) = window_query.single() else { return };
    let Ok(mut surface) = surface_query.single_mut() else { return };
    let Ok((camera, camera_gtrans)) = camera_query.single() else { return };

    use bevy::input::mouse::MouseScrollUnit;
    match on.unit {
        MouseScrollUnit::Line => {
            let Some(mouse_pos) = window.cursor_position() else { return };

            let Ok(unscaled_cursor_pos) = camera.viewport_to_world_2d(camera_gtrans, mouse_pos) else { return };
            let old_pos = unscaled_cursor_pos.as_dvec2() * surface.scale;
            surface.scale *= 1. - (on.y as f64)*0.2;
            let new_pos = unscaled_cursor_pos.as_dvec2() * surface.scale;
            let delta = new_pos - old_pos;
            surface.center.x -= delta.x;
            surface.center.y += delta.y;

            commands.trigger(RedrawEvent);
        },
        MouseScrollUnit::Pixel => {
            let Some(mouse_pos) = window.cursor_position() else { return };
            let Ok(unscaled_cursor_pos) = camera.viewport_to_world_2d(camera_gtrans, mouse_pos) else { return };
            let old_pos = unscaled_cursor_pos.as_dvec2() * surface.scale;
            surface.scale *= 1. - (on.y as f64) * 0.002; // much smaller factor than 0.2
            let new_pos = unscaled_cursor_pos.as_dvec2() * surface.scale;
            let delta = new_pos - old_pos;
            surface.center.x -= delta.x;
            surface.center.y += delta.y;
            commands.trigger(RedrawEvent);
        }
    }
}

fn handle_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut surface_query: Query<&mut MandelbrotRender>,
    mut commands: Commands
) {
    let Ok(mut surface) = surface_query.single_mut() else { return };
    let mut redraw = false;

    if keys.pressed(KeyCode::ArrowUp) {
        surface.depth = (surface.depth+1).min(500);
        redraw = true;
    } else if keys.pressed(KeyCode::ArrowDown) {
        surface.depth = (surface.depth-1).max(1);
        redraw = true;
    }

    if keys.pressed(KeyCode::KeyW) {
        surface.center.y -= surface.scale;
        redraw = true;
    }
    if keys.pressed(KeyCode::KeyA) {
        surface.center.x -= surface.scale;
        redraw = true;
    }
    if keys.pressed(KeyCode::KeyS) {
        surface.center.y += surface.scale;
        redraw = true;
    }
    if keys.pressed(KeyCode::KeyD) {
        surface.center.x += surface.scale;
        redraw = true;
    }

    if redraw {
        commands.trigger(RedrawEvent);
    }
}




#[derive(Event)]
struct RedrawEvent;

fn handle_redraw(
    _: On<RedrawEvent>,
    query: Query<&MandelbrotRender>,
    mut assets: ResMut<Assets<Image>>
) {
    let mr = query.single().unwrap();
    let mut image = assets.get_mut(mr.image_handle.id()).unwrap();

    draw_image(&mut image, mr);
}

fn draw_image(
    img: &mut Image,
    surface: &MandelbrotRender
) {
    let img_size = img.size().as_dvec2();
    let x_min = surface.center.x - surface.scale * img_size.x / 2.;
    let y_min = surface.center.y - surface.scale * img_size.y / 2.;

    let Some(data) = img.data.as_mut() else { return };
    
    // RGBA pixels
    #[cfg(not(target_arch = "wasm32"))]
    data.par_chunks_exact_mut(4).enumerate().for_each(|(i, pixel)| {
        let x = x_min + (i % img_size.x as usize) as f64*surface.scale;
        let y = y_min + (i / img_size.x as usize) as f64*surface.scale;

        let color = get_color(x, y, surface.depth);
        
        pixel.copy_from_slice(&[
            color.0,
            color.1,
            color.2,
            color.3
        ]);

    });

    #[cfg(target_arch = "wasm32")]
    data.chunks_exact_mut(4).enumerate().for_each(|(i, pixel)| {
        let x = x_min + (i % img_size.x as usize) as f64*surface.scale;
        let y = y_min + (i / img_size.x as usize) as f64*surface.scale;

        let color = get_color(x, y, surface.depth);
        
        pixel.copy_from_slice(&[
            color.0,
            color.1,
            color.2,
            color.3
        ]);

    });

    

}

/// Points in the set are black. Other points are colored by how quickly they escape,
/// so a point keeps its color when the maximum iterations change.
#[inline(always)]
fn get_color(cx: f64, cy: f64, max_depth: u32) -> (u8, u8, u8, u8) {
    match escape_count(cx, cy, max_depth) {
        None => (0, 0, 0, 255),
        Some(count) => palette(count / PALETTE_PERIOD),
    }
}

/// Number of escape iterations covered by one cycle of the palette.
const PALETTE_PERIOD: f32 = 32.;

/// Fractional number of iterations before the point escapes, or `None` if it takes `max_depth` or more.
#[inline(always)]
fn escape_count(cx: f64, cy: f64, max_depth: u32) -> Option<f32> {
    let mut zx = 0.0;
    let mut zy = 0.0;

    let mut zx2 = 0.0;
    let mut zy2 = 0.0;

    let mut iter = 0;

    while zx2 + zy2 <= 4.0 && iter < max_depth {
        zy = 2.0 * zx * zy + cy;
        zx = zx2 - zy2 + cx;

        zx2 = zx * zx;
        zy2 = zy * zy;

        iter += 1;
    }

    if iter == max_depth {
        return None;
    }

    // The fractional part is only accurate far from the origin, so iterate a little further.
    for _ in 0..8 {
        if zx2 + zy2 > 65536.0 {
            break;
        }
        zy = 2.0 * zx * zy + cy;
        zx = zx2 - zy2 + cx;

        zx2 = zx * zx;
        zy2 = zy * zy;

        iter += 1;
    }

    // An escaping |z| roughly squares every iteration, so log2(log2(|z|)) grows by one each time.
    let log_abs_z = ((zx2 + zy2) as f32).log2() / 2.;
    // Points very far from the origin would otherwise be negative.
    Some((iter as f32 + 1. - log_abs_z.log2()).max(0.))
}

/// Cyclic gradient that repeats every time `t` increases by one: dark blue, light blue, cream, orange, brown.
#[inline(always)]
fn palette(t: f32) -> (u8, u8, u8, u8) {
    let channel = |offset: f32| (255. * (0.5 - 0.5 * ((t + offset) * std::f32::consts::TAU).cos())) as u8;
    (channel(0.), channel(0.1), channel(0.2), 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 4] = [0, 0, 0, 255];

    fn blank_image(width: u32, height: u32) -> Image {
        Image::new_fill(
            Extent3d { width, height, depth_or_array_layers: 1 },
            TextureDimension::D2,
            &[255, 0, 0, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        )
    }

    fn pixel(img: &Image, x: u32, y: u32) -> [u8; 4] {
        img.pixel_bytes(UVec3::new(x, y, 0)).unwrap().try_into().unwrap()
    }

    #[test]
    fn points_in_the_set_are_black() {
        assert_eq!(get_color(0., 0., 100), (0, 0, 0, 255));
        assert_eq!(get_color(-1., 0., 100), (0, 0, 0, 255));
    }

    #[test]
    fn points_outside_the_set_are_colored() {
        assert_ne!(get_color(3., 0., 10), (0, 0, 0, 255));
        assert_ne!(get_color(0.3, 0.6, 500), (0, 0, 0, 255));
    }

    #[test]
    fn color_does_not_depend_on_max_iterations() {
        let color = get_color(0.5, 0.5, 10);
        assert_ne!(color, (0, 0, 0, 255));
        for depth in 11..=500 {
            assert_eq!(get_color(0.5, 0.5, depth), color);
        }
    }

    #[test]
    fn colors_change_smoothly() {
        // From just outside the set to well past where points escape immediately
        let colors: Vec<_> = (0..30_000).map(|i| get_color(0.3 + i as f64 * 0.0001, 0., 500)).collect();
        for pair in colors.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let step = a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)).max(a.2.abs_diff(b.2));
            assert!(step <= 4, "{a:?} -> {b:?}");
        }
    }

    #[test]
    fn extremely_distant_points_have_the_first_palette_color() {
        for distance in [1e100, 1e200, f64::MAX] {
            assert_eq!(get_color(distance, distance, 500), palette(0.));
        }
    }

    #[test]
    fn draw_image_maps_pixels_to_the_complex_plane() {
        let mut img = blank_image(40, 20);
        let surface = MandelbrotRender {
            image_handle: Handle::default(),
            depth: 50,
            scale: 0.1,
            center: DVec2::ZERO,
        };
        draw_image(&mut img, &surface);

        assert_eq!(pixel(&img, 20, 10), BLACK); // 0 + 0i
        assert_eq!(pixel(&img, 10, 10), BLACK); // -1 + 0i
        assert_ne!(pixel(&img, 30, 10), BLACK); // 1 + 0i
        assert_ne!(pixel(&img, 0, 0), BLACK); // -2 - 1i
    }

    #[test]
    fn resizing_the_window_replaces_and_redraws_the_image() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_message::<WindowResized>()
            .add_systems(Update, window_resized)
            .add_observer(handle_redraw);

        let old = app.world_mut().resource_mut::<Assets<Image>>().add(blank_image(8, 8));
        let entity = app.world_mut().spawn((
            Sprite::from_image(old.clone()),
            MandelbrotRender { image_handle: old.clone(), depth: 50, scale: 0.1, center: DVec2::ZERO },
        )).id();
        let window = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(WindowResized { window, width: 40., height: 20. });
        app.update();

        let surface = app.world().get::<MandelbrotRender>(entity).unwrap();
        let sprite = app.world().get::<Sprite>(entity).unwrap();
        assert_ne!(surface.image_handle, old, "the sprite would keep showing the old texture");
        assert_eq!(surface.image_handle, sprite.image);

        let images = app.world().resource::<Assets<Image>>();
        assert_eq!(images.len(), 1, "the old image should be removed");
        let img = images.get(&surface.image_handle).unwrap();
        assert_eq!(img.size(), UVec2::new(40, 20));
        assert_eq!(pixel(img, 20, 10), BLACK);
    }
}
