mod mandelbrot;

use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::dev_tools::fps_overlay::FpsOverlayPlugin;
use bevy::input::mouse::MouseScrollUnit;
use bevy::math::DVec2;
use bevy::picking::pointer::PointerId;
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
                    // `canvas` is left unset so that the web build works in any page: it adds its own.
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
        .add_observer(handle_press)
        .add_observer(handle_drag)
        .run();
}

/// What to draw. The image is redrawn at the end of any frame where this changes.
#[derive(Component)]
#[require(Canvas, Grabbed)]
struct MandelbrotRender {
    pub image_handle: Handle<Image>,
    pub depth: u32,
    pub scale: f64,
    pub center: DVec2,
}

/// Draws the image of the `MandelbrotRender` on the same entity.
#[derive(Component, Default)]
struct Canvas(Renderer);

/// The pointer that last pressed the image, and the point that was under it.
#[derive(Component, Default)]
struct Grabbed(Option<(PointerId, DVec2)>);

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

/// Position in the viewport relative to the center of the image, in pixels, with y increasing downwards.
fn offset_from_center(
    camera: &Camera,
    camera_gtrans: &GlobalTransform,
    position: Vec2,
) -> Option<DVec2> {
    let world_pos = camera.viewport_to_world_2d(camera_gtrans, position).ok()?;
    Some(world_pos.as_dvec2() * DVec2::new(1., -1.))
}

/// Remembers which point was pressed, for `handle_drag` to keep under the pointer.
fn handle_press(
    on: On<PointerPress>,
    mut surface_query: Query<(&MandelbrotRender, &mut Grabbed)>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
) {
    if on.button != PointerButton::Primary {
        return;
    }
    let Ok((camera, camera_gtrans)) = camera_query.single() else {
        return;
    };
    let Ok((surface, mut grabbed)) = surface_query.single_mut() else {
        return;
    };
    let Some(offset) = offset_from_center(camera, camera_gtrans, on.pointer.position) else {
        return;
    };
    grabbed.0 = Some((on.pointer.id, surface.center + offset * surface.scale));
}

/// Moves the image so that the point that was pressed is under the pointer.
///
/// Using that point instead of the distance moved means that errors don't add up, that zooming while
/// dragging works, and that it doesn't matter if the event is also sent to the target's parents.
fn handle_drag(
    on: On<PointerDrag>,
    mut surface_query: Query<(&mut MandelbrotRender, &Grabbed)>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
) {
    if on.button != PointerButton::Primary {
        return;
    }
    let Ok((camera, camera_gtrans)) = camera_query.single() else {
        return;
    };
    let Ok((mut surface, grabbed)) = surface_query.single_mut() else {
        return;
    };
    let Some((_, point)) = grabbed.0.filter(|(id, _)| *id == on.pointer.id) else {
        return;
    };
    let Some(offset) = offset_from_center(camera, camera_gtrans, on.pointer.position) else {
        return;
    };

    // The renderer can only reuse the image when moving by whole pixels. The pointer can be between
    // pixels on high-density screens, where this is at most half a pixel off.
    let pixels = ((point - surface.center) / surface.scale - offset).round();
    if pixels != DVec2::ZERO {
        let movement = pixels * surface.scale;
        surface.center += movement;
    }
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
    use bevy::camera::{CameraProjection, NormalizedRenderTarget, RenderTargetInfo};
    use bevy::input::touch::TouchPhase;
    use bevy::picking::{backend::HitData, pointer::Location};
    use bevy::window::WindowRef;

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

    /// Adds a 16x16 window with a camera, and text inside another entity. Returns the window and text.
    fn add_window(app: &mut App) -> (Entity, Entity) {
        let window = Window {
            resolution: (16, 16).into(),
            ..default()
        };
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::splat(16),
            scale_factor: 1.,
        });
        let mut projection = OrthographicProjection::default_2d();
        projection.update(16., 16.);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        app.world_mut().spawn((camera, GlobalTransform::IDENTITY));

        let text = app.world_mut().spawn_empty().id();
        app.world_mut().spawn_empty().add_child(text);
        (window, text)
    }

    fn pointer(window: Entity, id: PointerId, position: Vec2) -> Pointer {
        let target =
            NormalizedRenderTarget::Window(WindowRef::Entity(window).normalize(None).unwrap());
        Pointer::new(id, Location { target, position })
    }

    fn scroll(app: &mut App, (window, entity): (Entity, Entity), position: Vec2, lines: f32) {
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(position));
        app.world_mut().trigger(PointerScroll {
            entity,
            pointer: pointer(window, PointerId::Mouse, position),
            unit: MouseScrollUnit::Line,
            x: 0.,
            y: lines,
            hit: HitData::new(entity, 0., None, None),
            phase: TouchPhase::Moved,
        });
    }

    fn press(
        app: &mut App,
        (window, entity): (Entity, Entity),
        id: PointerId,
        button: PointerButton,
        position: Vec2,
    ) {
        app.world_mut().trigger(PointerPress {
            entity,
            pointer: pointer(window, id, position),
            button,
            hit: HitData::new(entity, 0., None, None),
            count: 1,
        });
    }

    fn drag(
        app: &mut App,
        (window, entity): (Entity, Entity),
        id: PointerId,
        button: PointerButton,
        [from, to]: [Vec2; 2],
    ) {
        app.world_mut().trigger(PointerDrag {
            entity,
            pointer: pointer(window, id, to),
            button,
            distance: to - from,
            delta: to - from,
        });
    }

    /// The point shown at a position in the 16x16 window.
    fn point_at(app: &App, entity: Entity, position: Vec2) -> DVec2 {
        let surface = surface(app, entity);
        surface.center + (position.as_dvec2() - 8.) * surface.scale
    }

    #[test]
    fn scrolling_over_text_zooms_once_around_the_cursor() {
        let (mut app, entity) = test_app();
        app.add_observer(handle_scroll);
        let target = add_window(&mut app);

        let cursor = Vec2::new(12., 4.);
        let before = point_at(&app, entity, cursor);
        scroll(&mut app, target, cursor, 1.);

        let scale = surface(&app, entity).scale;
        assert!((scale - 0.125 * 0.8).abs() < 1e-9, "scale is {scale}");
        // The point under the cursor stays the same
        let after = point_at(&app, entity, cursor);
        assert!((after - before).length() < 1e-6, "{before} became {after}");
    }

    #[test]
    fn dragging_keeps_the_same_point_under_the_pointer() {
        for scale in [1., 0.125, 1e-6, 1e-12] {
            let (mut app, entity) = test_app();
            app.add_observer(handle_press).add_observer(handle_drag);
            let target = add_window(&mut app);
            app.world_mut()
                .get_mut::<MandelbrotRender>(entity)
                .unwrap()
                .scale = scale;

            // The last positions are between pixels, and outside the window
            let start = Vec2::new(12., 4.);
            let path = [(11., 6.), (3., 9.), (3.4, 9.7), (-20.3, 40.6)].map(Vec2::from);
            let point = point_at(&app, entity, start);
            press(
                &mut app,
                target,
                PointerId::Mouse,
                PointerButton::Primary,
                start,
            );
            let mut previous = start;
            for position in path {
                drag(
                    &mut app,
                    target,
                    PointerId::Mouse,
                    PointerButton::Primary,
                    [previous, position],
                );
                previous = position;
                let error = (point_at(&app, entity, position) - point) / scale;
                assert!(
                    error.abs().max_element() < 0.51,
                    "off by {error} pixels at {position} with scale {scale}"
                );
                // Only whole pixels, so that the renderer can reuse the image
                let moved = surface(&app, entity).center / scale;
                assert!(
                    (moved - moved.round()).abs().max_element() < 1e-3,
                    "moved by {moved} pixels"
                );
                app.update();
                assert_is_drawn(&app, entity);
            }
        }
    }

    #[test]
    fn zooming_while_dragging_keeps_the_same_point_under_the_pointer() {
        let (mut app, entity) = test_app();
        app.add_observer(handle_scroll)
            .add_observer(handle_press)
            .add_observer(handle_drag);
        let target = add_window(&mut app);

        let positions = [(12., 4.), (5.4, 6.3), (9., 11.), (2.7, 3.)].map(Vec2::from);
        let point = point_at(&app, entity, positions[0]);
        press(
            &mut app,
            target,
            PointerId::Mouse,
            PointerButton::Primary,
            positions[0],
        );
        for (step, lines) in positions.windows(2).zip([5., -8., 3.]) {
            // The scroll handler already sees the new position, as when both happen in one frame
            scroll(&mut app, target, step[1], lines);
            drag(
                &mut app,
                target,
                PointerId::Mouse,
                PointerButton::Primary,
                [step[0], step[1]],
            );
            let error = (point_at(&app, entity, step[1]) - point) / surface(&app, entity).scale;
            assert!(error.abs().max_element() < 0.51, "off by {error} pixels");
        }
    }

    #[test]
    fn only_the_pressed_pointer_and_primary_button_drag() {
        let (mut app, entity) = test_app();
        app.add_observer(handle_press).add_observer(handle_drag);
        let target = add_window(&mut app);
        let path = [Vec2::new(12., 4.), Vec2::new(3., 9.)];

        for button in [PointerButton::Secondary, PointerButton::Middle] {
            press(&mut app, target, PointerId::Mouse, button, path[0]);
            drag(&mut app, target, PointerId::Mouse, button, path);
        }
        assert_eq!(surface(&app, entity).center, DVec2::ZERO);

        // With two fingers, the image follows the last one to touch it
        for id in [1, 2].map(PointerId::Touch) {
            press(&mut app, target, id, PointerButton::Primary, path[0]);
        }
        let mut drag_finger = |id| {
            drag(
                &mut app,
                target,
                PointerId::Touch(id),
                PointerButton::Primary,
                path,
            );
            surface(&app, entity).center
        };
        assert_eq!(drag_finger(1), DVec2::ZERO);
        assert_eq!(drag_finger(2), DVec2::new(9., -5.) * 0.125);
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
