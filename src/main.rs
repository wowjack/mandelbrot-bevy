mod mandelbrot;

use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::dev_tools::fps_overlay::FpsOverlayPlugin;
use bevy::input::mouse::MouseScrollUnit;
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::time::Real;
use bevy::window::{PrimaryWindow, RequestRedraw, WindowResized};
use bevy::winit::WinitSettings;

use mandelbrot::{Renderer, View};

/// How long to keep rendering frames after the view changes.
const SETTLE_TIME: Duration = Duration::from_millis(500);

/// Highest maximum iterations that can be selected.
const MAX_DEPTH: u32 = 5000;

/// How much scrolling by one line changes the scale.
const ZOOM_PER_LINE: f64 = 0.8;

/// Pixels of scrolling that zoom as much as one line.
const PIXELS_PER_LINE: f32 = 100.;

/// Most lines that one scroll event can zoom by.
const MAX_SCROLL_LINES: f32 = 10.;

fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Mandelbrot".into(),
                    // These only affect the web build. The canvas is in `web/index.html`.
                    canvas: Some("#mandelbrot".into()),
                    fit_canvas_to_parent: true,
                    // Keep browser shortcuts such as reloading the page working.
                    prevent_default_event_handling: false,
                    ..default()
                }),
                ..default()
            }),
            FpsOverlayPlugin::default(),
        ))
        .add_systems(Startup, init)
        // Only render when there is input, or when `keep_rendering` asks for it.
        .insert_resource(WinitSettings::desktop_app())
        .add_systems(
            Update,
            (
                (window_resized, handle_keys, redraw, keep_rendering).chain(),
                update_cursor_text,
                update_depth_text,
            ),
        )
        .add_observer(handle_scroll)
        .run();
}

/// What to draw. The image is redrawn at the end of any frame where this changes.
#[derive(Component)]
#[require(Canvas)]
struct MandelbrotRender {
    pub image_handle: Handle<Image>,
    pub depth: u32,
    pub scale: f64,
    pub center: DVec2,
}

/// Draws the image of the `MandelbrotRender` on the same entity.
#[derive(Component, Default)]
struct Canvas(Renderer);

fn init(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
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
            center: DVec2::new(0., 0.),
        },
    ));

    commands
        .spawn(Node {
            width: Val::Percent(100.),
            flex_direction: FlexDirection::RowReverse,
            column_gap: Val::Px(50.),
            padding: UiRect::axes(Val::Px(20.), Val::Px(5.)),
            ..default()
        })
        .with_children(|builder| {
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
    surface_query: Query<&MandelbrotRender>,
) {
    let Ok((camera, gtrans)) = camera_query.single() else {
        return;
    };

    for mut text in text_query.iter_mut() {
        let Ok(surface) = surface_query.single() else {
            return;
        };
        let Ok(window) = window_query.single() else {
            return;
        };
        let Some(cursor_pos) = window.cursor_position() else {
            return;
        };
        let Ok(world_pos) = camera.viewport_to_world_2d(gtrans, cursor_pos) else {
            return;
        };
        let image_pos = world_pos.as_dvec2() * surface.scale + surface.center * DVec2::new(1., -1.);
        text.0 = format!("CURSOR POS: {:.5} {:.5}", image_pos.x, image_pos.y);
    }
}

#[derive(Component)]
#[require(Node, TextFont = TextFont::from_font_size(FontSize::Px(20.)), Text = Text::new("MAX ITERATIONS: "))]
struct DepthText;

fn update_depth_text(
    mut text_query: Query<&mut Text, With<DepthText>>,
    surface_query: Query<&MandelbrotRender>,
) {
    for mut text in text_query.iter_mut() {
        let Ok(surface) = surface_query.single() else {
            return;
        };
        text.0 = format!("MAX ITERATIONS: {}", surface.depth);
    }
}

fn window_resized(
    mut messages: MessageReader<WindowResized>,
    mut surface_query: Query<(&mut MandelbrotRender, &mut Sprite)>,
    mut assets: ResMut<Assets<Image>>,
) {
    // Only the final size matters if there were several resizes since the last frame.
    let Some(message) = messages.read().last() else {
        return;
    };
    let Ok((mut surface, mut sprite)) = surface_query.single_mut() else {
        return;
    };
    let Some(mut img) = assets.remove(surface.image_handle.id()) else {
        return;
    };

    img.resize(Extent3d {
        width: message.width as u32,
        height: message.height as u32,
        depth_or_array_layers: 1,
    });

    // Resizing allocates a new GPU texture, but a sprite's material only binds the texture once.
    // A new handle gives the sprite a new material, otherwise it would keep showing the old texture.
    let handle = assets.add(img);
    sprite.image = handle.clone();
    surface.image_handle = handle;
}

#[expect(
    dead_code,
    reason = "drag to pan is disabled; add it as an observer in main to enable it"
)]
fn handle_drag(
    on: On<PointerDrag>,
    mut surface_query: Query<&mut MandelbrotRender>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
) {
    let Ok((camera, camera_gtrans)) = camera_query.single() else {
        return;
    };
    let Ok(delta_pos) = camera.viewport_to_world_2d(camera_gtrans, on.delta) else {
        return;
    };
    let Ok(zero_pos) = camera.viewport_to_world_2d(camera_gtrans, Vec2::ZERO) else {
        return;
    };
    let delta = delta_pos - zero_pos;

    let Ok(mut surface) = surface_query.single_mut() else {
        return;
    };
    let scale = surface.scale;
    surface.center.x -= delta.x as f64 * scale;
    surface.center.y += delta.y as f64 * scale;
}

fn handle_scroll(
    mut on: On<PointerScroll>,
    mut surface_query: Query<&mut MandelbrotRender>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
) {
    // Otherwise scrolling over text zooms several times, as the event is also sent to the text's parent and the window.
    on.propagate(false);

    let Ok(window) = window_query.single() else {
        return;
    };
    let Ok(mut surface) = surface_query.single_mut() else {
        return;
    };
    let Ok((camera, camera_gtrans)) = camera_query.single() else {
        return;
    };

    let Some(mouse_pos) = window.cursor_position() else {
        return;
    };
    let Ok(unscaled_cursor_pos) = camera.viewport_to_world_2d(camera_gtrans, mouse_pos) else {
        return;
    };
    let old_pos = unscaled_cursor_pos.as_dvec2() * surface.scale;
    surface.scale *= zoom_factor(on.unit, on.y);
    let new_pos = unscaled_cursor_pos.as_dvec2() * surface.scale;
    let delta = new_pos - old_pos;
    surface.center.x -= delta.x;
    surface.center.y += delta.y;
}

/// What to multiply the scale by after scrolling by `amount`.
///
/// This is always positive and finite, however far a device or browser reports scrolling at once.
fn zoom_factor(unit: MouseScrollUnit, amount: f32) -> f64 {
    let lines = match unit {
        MouseScrollUnit::Line => amount,
        MouseScrollUnit::Pixel => amount / PIXELS_PER_LINE,
    };
    ZOOM_PER_LINE.powf(lines.clamp(-MAX_SCROLL_LINES, MAX_SCROLL_LINES).into())
}

fn handle_keys(keys: Res<ButtonInput<KeyCode>>, mut surface_query: Query<&mut MandelbrotRender>) {
    let Ok(mut surface) = surface_query.single_mut() else {
        return;
    };

    // Proportional, so that high values don't take long to reach and low values can be selected precisely.
    let depth_step = (surface.depth / 50).max(1);
    if keys.pressed(KeyCode::ArrowUp) {
        surface.depth = (surface.depth + depth_step).min(MAX_DEPTH);
    } else if keys.pressed(KeyCode::ArrowDown) {
        surface.depth = (surface.depth - depth_step).max(1);
    }

    if keys.pressed(KeyCode::KeyW) {
        surface.center.y -= surface.scale;
    }
    if keys.pressed(KeyCode::KeyA) {
        surface.center.x -= surface.scale;
    }
    if keys.pressed(KeyCode::KeyS) {
        surface.center.y += surface.scale;
    }
    if keys.pressed(KeyCode::KeyD) {
        surface.center.x += surface.scale;
    }
}

fn redraw(
    mut query: Query<(&MandelbrotRender, &mut Canvas), Changed<MandelbrotRender>>,
    mut assets: ResMut<Assets<Image>>,
) {
    let Ok((surface, mut canvas)) = query.single_mut() else {
        return;
    };
    let mut image = assets
        .get_mut(surface.image_handle.id())
        .expect("the image is never unloaded");

    let size = image.size();
    let data = image
        .data
        .as_mut()
        .expect("the image is kept in the main world");
    canvas.0.draw(
        data,
        size,
        View {
            center: surface.center,
            scale: surface.scale,
            depth: surface.depth,
        },
    );
}

/// Requests frames for a while after the view changes.
///
/// A changed image can take a few frames to reach the screen, as Bevy prepares it in the background.
/// This also makes holding a key smooth, as it changes the view every frame.
fn keep_rendering(
    changed: Query<(), Changed<MandelbrotRender>>,
    time: Res<Time<Real>>,
    mut last_change: Local<Duration>,
    mut requests: MessageWriter<RequestRedraw>,
) {
    if !changed.is_empty() {
        *last_change = time.elapsed();
    }
    if time.elapsed() - *last_change < SETTLE_TIME {
        requests.write(RequestRedraw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app without a window that shows a 16x16 image.
    fn test_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Real>>()
            .add_message::<WindowResized>()
            .add_message::<RequestRedraw>()
            .add_systems(
                Update,
                (window_resized, handle_keys, redraw, keep_rendering).chain(),
            );

        let image = Image::new_fill(
            Extent3d {
                width: 16,
                height: 16,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[255, 0, 0, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        );
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        let entity = app
            .world_mut()
            .spawn((
                Sprite::from_image(handle.clone()),
                MandelbrotRender {
                    image_handle: handle,
                    depth: 50,
                    scale: 0.125,
                    center: DVec2::ZERO,
                },
            ))
            .id();
        (app, entity)
    }

    fn surface(app: &App, entity: Entity) -> &MandelbrotRender {
        app.world().get(entity).unwrap()
    }

    /// Checks that the image shows the current view.
    fn assert_is_drawn(app: &App, entity: Entity) {
        let surface = surface(app, entity);
        let image = app
            .world()
            .resource::<Assets<Image>>()
            .get(&surface.image_handle)
            .unwrap();
        let mut expected = vec![0; image.data.as_ref().unwrap().len()];
        let view = View {
            center: surface.center,
            scale: surface.scale,
            depth: surface.depth,
        };
        Renderer::default().draw(&mut expected, image.size(), view);
        assert!(
            image.data.as_ref() == Some(&expected),
            "the image is out of date"
        );
    }

    #[test]
    fn the_image_is_drawn_in_the_first_frame() {
        let (mut app, entity) = test_app();
        app.update();
        assert_is_drawn(&app, entity);
    }

    #[test]
    fn resizing_the_window_replaces_and_redraws_the_image() {
        let (mut app, entity) = test_app();
        app.update();
        let old = surface(&app, entity).image_handle.clone();

        let window = app.world_mut().spawn_empty().id();
        for width in [20., 30., 40.] {
            app.world_mut().write_message(WindowResized {
                window,
                width,
                height: 20.,
            });
        }
        app.update();

        let handle = &surface(&app, entity).image_handle;
        assert_ne!(
            *handle, old,
            "the sprite would keep showing the old texture"
        );
        assert_eq!(*handle, app.world().get::<Sprite>(entity).unwrap().image);

        let images = app.world().resource::<Assets<Image>>();
        assert_eq!(images.len(), 1, "the old image should be removed");
        assert_eq!(images.get(handle).unwrap().size(), UVec2::new(40, 20));
        assert_is_drawn(&app, entity);
    }

    #[test]
    fn holding_keys_changes_the_view_every_frame() {
        let (mut app, entity) = test_app();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowUp);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);
        for frame in 1..=3 {
            app.update();
            assert_eq!(surface(&app, entity).depth, 50 + frame);
            assert_eq!(surface(&app, entity).center.x, 0.125 * frame as f64);
            assert_is_drawn(&app, entity);
        }
    }

    #[test]
    fn holding_the_arrow_keys_reaches_the_depth_limits_in_seconds() {
        let (mut app, entity) = test_app();
        for (key, limit) in [(KeyCode::ArrowUp, MAX_DEPTH), (KeyCode::ArrowDown, 1)] {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
            // Six seconds at 60 frames per second
            for _ in 0..360 {
                app.update();
            }
            assert_eq!(surface(&app, entity).depth, limit);
            assert_is_drawn(&app, entity);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(key);
        }
    }

    #[test]
    fn scrolling_over_text_zooms_once_around_the_cursor() {
        use bevy::camera::{CameraProjection, NormalizedRenderTarget, RenderTargetInfo};
        use bevy::input::touch::TouchPhase;
        use bevy::picking::{
            backend::HitData,
            pointer::{Location, PointerId},
        };
        use bevy::window::WindowRef;

        let (mut app, entity) = test_app();
        app.add_observer(handle_scroll);

        // The cursor is 4 pixels right of and above the center of a 16x16 window
        let mut window = Window {
            resolution: (16, 16).into(),
            ..default()
        };
        window.set_cursor_position(Some(Vec2::new(12., 4.)));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::splat(16),
            scale_factor: 1.,
        });
        let mut projection = OrthographicProjection::default_2d();
        projection.update(16., 16.);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        let camera = app
            .world_mut()
            .spawn((camera, GlobalTransform::IDENTITY))
            .id();

        let text = app.world_mut().spawn_empty().id();
        app.world_mut().spawn_empty().add_child(text);
        let target =
            NormalizedRenderTarget::Window(WindowRef::Entity(window).normalize(None).unwrap());
        app.world_mut().trigger(PointerScroll {
            entity: text,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target,
                    position: Vec2::new(12., 4.),
                },
            ),
            unit: MouseScrollUnit::Line,
            x: 0.,
            y: 1.,
            hit: HitData::new(camera, 0., None, None),
            phase: TouchPhase::Moved,
        });

        let surface = surface(&app, entity);
        assert!(
            (surface.scale - 0.125 * 0.8).abs() < 1e-9,
            "scale is {}",
            surface.scale
        );
        // The point under the cursor stays the same
        let under_cursor = surface.center + DVec2::new(4., -4.) * surface.scale;
        assert!(
            (under_cursor - DVec2::new(4., -4.) * 0.125).length() < 1e-6,
            "{under_cursor}"
        );
    }

    #[test]
    fn large_scroll_events_keep_the_scale_positive() {
        for unit in [MouseScrollUnit::Line, MouseScrollUnit::Pixel] {
            // The zoom used to be linear, which gave zero or less from 5 lines or 500 pixels
            for amount in [5., 10., 500., 1000., f32::MAX, f32::INFINITY] {
                let (zoom_in, zoom_out) = (zoom_factor(unit, amount), zoom_factor(unit, -amount));
                assert!(zoom_in > 0. && zoom_in < 1., "{unit:?} {amount}: {zoom_in}");
                assert!(
                    zoom_out > 1. && zoom_out.is_finite(),
                    "{unit:?} {amount}: {zoom_out}"
                );
            }
        }
    }

    #[test]
    fn frames_are_only_requested_shortly_after_a_change() {
        let (mut app, entity) = test_app();
        let mut update = |change: bool, elapsed: Duration| {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(elapsed);
            if change {
                app.world_mut()
                    .get_mut::<MandelbrotRender>(entity)
                    .unwrap()
                    .depth += 1;
            }
            app.update();
            app.world_mut()
                .resource_mut::<Messages<RequestRedraw>>()
                .drain()
                .count()
        };
        assert_eq!(update(false, Duration::ZERO), 1, "after starting");
        assert_eq!(update(false, SETTLE_TIME / 2), 1);
        assert_eq!(update(false, SETTLE_TIME), 0);
        assert_eq!(update(true, SETTLE_TIME), 1, "after a change");
        assert_eq!(update(false, SETTLE_TIME), 0);
    }
}
