use crate::camera_distance::{self, NEAR_PLANE, ThirdPerson, View, VisualShapes};
use crate::medium::{self, NearPlaneFrame};
use crate::underwater_vision::{UnderwaterVisionTicks, reset_ticks_on, tick_underwater_vision};
use bevy::camera::CameraUpdateSystems;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::common_conditions::input_just_pressed;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::Msaa;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_options::{ClientOptions, VIEW_DISTANCE_DEFAULT};
use mcrs_minecraft_client_player::{
    LocalMotion, LocalPlayerAvatar, LocalPlayerTick, Sprint, local_dimensions,
};
use mcrs_minecraft_client_session::{
    ChunkCacheRadius, LocalPlayer, RequestedViewDistance, look_direction,
};
use mcrs_minecraft_client_world::EyeInWaterSystems;
use mcrs_minecraft_engine_entity_visual::CameraMode;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_value::ShownHealth;
use mcrs_minecraft_entity_visual::{Living, TickRun};
use mcrs_minecraft_fog::CameraMedium;
use mcrs_minecraft_game_mode::AbilitySpeeds;
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
use mcrs_minecraft_numeric::{Ticked, lerp};
use mcrs_minecraft_render_frame::CameraOrigin;
use mcrs_minecraft_render_terrain::RenderDistance;

const BASE_MOVEMENT_SPEED: f32 = 0.1;
const SPRINT_SPEED_MODIFIER: f32 = 0.3;
const FLYING_MODIFIER: f32 = 1.1;
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 1.5;
const DEATH_ZOOM_TICKS: f32 = 20.0;
const FLUID_ZOOM: f32 = 6.0 / 7.0;
const BLOCKS_PER_CHUNK_OF_RENDER_DISTANCE: f32 = 64.0;
const CLOUD_RANGE: u8 = 128;
const BLOCKS_PER_CHUNK_OF_CLOUD_RANGE: f32 = 16.0;

pub struct CameraPlugin;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorFocus {
    #[default]
    Interface,
    World,
}

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FovOptions>()
            .init_resource::<CursorFocus>()
            .init_resource::<VisualShapes>()
            .init_resource::<CameraMode>()
            .init_resource::<PerspectivePresses>()
            .insert_resource(RenderDistance(VIEW_DISTANCE_DEFAULT))
            .register_required_components::<LocalPlayer, Transform>()
            .register_required_components::<LocalPlayer, UnderwaterVisionTicks>()
            .add_observer(reset_ticks_on)
            .add_systems(Startup, spawn_camera)
            .add_systems(
                Update,
                (
                    count_perspective_press
                        .run_if(input_just_pressed(KeyCode::F5))
                        .run_if(resource_equals(CursorFocus::World)),
                    discard_perspective_presses
                        .run_if(presses_counted)
                        .run_if(resource_equals(CursorFocus::Interface)),
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    apply_perspective_presses.run_if(presses_counted),
                    tick_camera,
                    tick_underwater_vision.after(EyeInWaterSystems),
                )
                    .chain()
                    .before(LocalPlayerTick),
            )
            .add_systems(
                PostUpdate,
                (
                    camera_distance::index_visual_shapes
                        .run_if(resource_exists_and_changed::<Blocks>),
                    place_camera,
                    detect_camera_medium.run_if(
                        resource_exists::<ColumnStore>
                            .and_then(resource_exists::<Blocks>)
                            .and_then(resource_exists::<CameraOrigin>),
                    ),
                    project_render_distance.run_if(
                        resource_exists_and_changed::<RequestedViewDistance>
                            .or_else(any_match_filter::<Changed<ChunkCacheRadius>>),
                    ),
                    follow_render_distance.run_if(resource_changed::<RenderDistance>),
                )
                    .chain()
                    .before(TransformSystems::Propagate)
                    .before(CameraUpdateSystems),
            );
    }
}

#[derive(Component, Debug, Clone, Copy, Default)]
#[require(CameraMedium)]
pub struct PlayerCamera;

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct FovOptions {
    pub fov: u8,
    pub effect_scale: f32,
}

impl Default for FovOptions {
    fn default() -> Self {
        let options = ClientOptions::default();
        Self {
            fov: options.fov,
            effect_scale: options.fov_effect_scale,
        }
    }
}

fn approach(value: &mut Ticked<f32>, target: f32) {
    value.advance(value.current + (target - value.current) * 0.5);
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewFilters {
    eye: Ticked<f32>,
    zoom: Ticked<f32>,
}

impl ViewFilters {
    fn tick(&mut self, eye_height: f32, target_zoom: f32) {
        approach(&mut self.eye, eye_height);
        approach(&mut self.zoom, target_zoom);
        self.zoom.current = self.zoom.current.clamp(MIN_ZOOM, MAX_ZOOM);
    }
}

#[derive(Component, Debug, Default)]
struct CameraFilters(Option<ViewFilters>);

impl CameraFilters {
    fn get_or_settle(&mut self, eye_height: f32, target_zoom: f32) -> &mut ViewFilters {
        self.0.get_or_insert(ViewFilters {
            eye: Ticked::new(eye_height),
            zoom: Ticked::new(target_zoom),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Motion {
    flying: bool,
    movement_speed: f32,
}

#[must_use]
fn movement_speed(attributes: Option<&Attributes>, sprint: Sprint) -> f32 {
    let received =
        attributes.and_then(|attributes| attributes.instances().value(Attribute::MovementSpeed));
    received.unwrap_or_else(|| {
        let base = f64::from(BASE_MOVEMENT_SPEED);
        if sprint.active {
            base * (1.0 + f64::from(SPRINT_SPEED_MODIFIER))
        } else {
            base
        }
    }) as f32
}

#[must_use]
fn target_zoom(motion: Motion, walking_speed: f32, effect_scale: f32) -> f32 {
    let mut modifier = 1.0;
    if motion.flying {
        modifier *= FLYING_MODIFIER;
    }
    if walking_speed != 0.0 {
        modifier *= (motion.movement_speed / walking_speed + 1.0) / 2.0;
    }
    1.0 + (modifier - 1.0) * effect_scale
}

#[must_use]
fn field_of_view(
    options: FovOptions,
    zoom: Ticked<f32>,
    partial_tick: f32,
    death_time: Option<u32>,
    previous_medium: CameraMedium,
) -> f32 {
    let mut fov = f32::from(options.fov) * zoom.at(partial_tick);
    if let Some(death_time) = death_time {
        let elapsed = u16::try_from(death_time).unwrap_or(u16::MAX);
        let ticks = (f32::from(elapsed) + partial_tick).min(DEATH_ZOOM_TICKS);
        let zoom_out = (1.0 - 500.0 / (ticks + 500.0)) * 2.0 + 1.0;
        fov /= lerp(options.effect_scale, 1.0, zoom_out);
    }
    if matches!(previous_medium, CameraMedium::Water | CameraMedium::Lava) {
        fov *= lerp(options.effect_scale, 1.0, FLUID_ZOOM);
    }
    fov
}

#[must_use]
fn death_time(living: &Living, health: ShownHealth) -> Option<u32> {
    health.is_dying().then_some(living.death_time)
}

#[must_use]
fn orientation(yaw: f32, pitch: f32) -> Quat {
    Transform::IDENTITY
        .looking_to(
            look_direction(yaw, pitch),
            look_direction(yaw, pitch - 90.0),
        )
        .rotation
}

#[must_use]
fn render_distance(requested: u8, server_radius: i32) -> u8 {
    match u8::try_from(server_radius) {
        Ok(radius) if radius > 0 => requested.min(radius),
        _ => requested,
    }
}

#[must_use]
fn far_plane(render_distance: u8) -> f32 {
    (f32::from(render_distance) * BLOCKS_PER_CHUNK_OF_RENDER_DISTANCE)
        .max(f32::from(CLOUD_RANGE) * BLOCKS_PER_CHUNK_OF_CLOUD_RANGE)
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn((
        PlayerCamera,
        CameraFilters::default(),
        Camera3d {
            depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING)
                .into(),
            ..default()
        },
        Msaa::Off,
        Tonemapping::None,
        Projection::Perspective(PerspectiveProjection {
            fov: f32::from(FovOptions::default().fov).to_radians(),
            near: NEAR_PLANE,
            near_clip_plane: Vec4::new(0.0, 0.0, -1.0, -NEAR_PLANE),
            far: far_plane(VIEW_DISTANCE_DEFAULT),
            ..default()
        }),
    ));
}

fn project_render_distance(
    requested: Option<Res<RequestedViewDistance>>,
    server: Option<Single<&ChunkCacheRadius>>,
    mut distance: ResMut<RenderDistance>,
) {
    let Some(requested) = requested else {
        return;
    };
    distance.set_if_neq(RenderDistance(render_distance(
        requested.0,
        server.map_or(0, |radius| radius.0),
    )));
}

fn follow_render_distance(
    distance: Res<RenderDistance>,
    mut projection: Single<&mut Projection, With<PlayerCamera>>,
) {
    let far = far_plane(distance.0);
    if let Projection::Perspective(perspective) = projection.as_ref()
        && perspective.far != far
        && let Projection::Perspective(perspective) = projection.as_mut()
    {
        perspective.far = far;
    }
}

fn flies(motion: Option<&LocalMotion>) -> bool {
    motion.is_some_and(|motion| motion.flight0)
}

fn walking_speed(speeds: Option<&AbilitySpeeds>) -> f32 {
    speeds.copied().unwrap_or_default().walking
}

#[derive(Resource, Default, PartialEq, Eq)]
struct PerspectivePresses(u32);

fn presses_counted(presses: Res<PerspectivePresses>) -> bool {
    presses.0 > 0
}

fn count_perspective_press(mut presses: ResMut<PerspectivePresses>) {
    let counted = PerspectivePresses(presses.0.saturating_add(1));
    presses.set_if_neq(counted);
}

fn discard_perspective_presses(mut presses: ResMut<PerspectivePresses>) {
    presses.set_if_neq(PerspectivePresses(0));
}

fn apply_perspective_presses(
    mut presses: ResMut<PerspectivePresses>,
    mut mode: ResMut<CameraMode>,
) {
    let count = presses.0;
    presses.set_if_neq(PerspectivePresses(0));
    let mut next = *mode;
    for _ in 0..count {
        next = next.next();
    }
    mode.set_if_neq(next);
}

fn tick_camera(
    options: Res<FovOptions>,
    player: Single<
        (
            Option<&LocalMotion>,
            Option<&AbilitySpeeds>,
            Option<&Attributes>,
            &Sprint,
        ),
        With<LocalPlayer>,
    >,
    mut filters: Single<&mut CameraFilters, With<PlayerCamera>>,
) {
    let (motion, speeds, attributes, &sprint) = *player;
    let eye = local_dimensions(motion, attributes).eye_height;
    let flight = Motion {
        flying: flies(motion),
        movement_speed: movement_speed(attributes, sprint),
    };
    let zoom = target_zoom(flight, walking_speed(speeds), options.effect_scale);
    filters.get_or_settle(eye, zoom).tick(eye, zoom);
}

fn place_camera(
    time: Res<Time<Fixed>>,
    options: Res<FovOptions>,
    player: Single<
        (
            &PhysicsTransform,
            &mcrs_minecraft_entity_visual::Motion,
            Option<&LocalMotion>,
            Option<&AbilitySpeeds>,
            &Sprint,
            Option<&Attributes>,
            &mut Transform,
        ),
        With<LocalPlayer>,
    >,
    third_person: ThirdPerson,
    avatar: Option<Single<(&Living, &ShownHealth, &TickRun), With<LocalPlayerAvatar>>>,
    camera: Single<
        (
            &mut CameraFilters,
            &mut Transform,
            &mut Projection,
            &CameraMedium,
        ),
        (With<PlayerCamera>, Without<LocalPlayer>),
    >,
    origin: Option<ResMut<CameraOrigin>>,
) {
    let (current, previous, motion, speeds, &sprint, attributes, mut player_transform) =
        player.into_inner();
    let (mut filters, mut camera, mut projection, &previous_medium) = camera.into_inner();
    let flight = Motion {
        flying: flies(motion),
        movement_speed: movement_speed(attributes, sprint),
    };
    let filters = *filters.get_or_settle(
        local_dimensions(motion, attributes).eye_height,
        target_zoom(flight, walking_speed(speeds), options.effect_scale),
    );
    let (death_time, death_ended, run) = avatar.map_or((None, false, TickRun::Ticks), |avatar| {
        let (living, &health, &run) = avatar.into_inner();
        (death_time(living, health), living.death_ended(), run)
    });
    let partial_tick = run.partial_tick(time.overstep_fraction());

    let frame_position = previous.previous.translation.lerp(
        current.translation,
        run.partial_tick(time.overstep_fraction_f64()),
    );
    let eye = frame_position + DVec3::Y * f64::from(filters.eye.at(partial_tick));
    let fov_degrees = field_of_view(
        *options,
        filters.zoom,
        partial_tick,
        death_time,
        previous_medium,
    );
    let mode = third_person.mode();
    let (yaw, pitch) =
        camera_distance::view_angles(mode, current.rotation.yaw(), current.rotation.pitch());
    let position = if mode.is_first_person() {
        eye
    } else {
        let direction = look_direction(yaw, pitch).as_dvec3().normalize();
        let view = View {
            position: eye,
            direction,
        };
        let aspect_ratio = match projection.as_ref() {
            Projection::Perspective(perspective) => perspective.aspect_ratio,
            _ => 1.0,
        };
        let offset = camera_distance::corner_offset(fov_degrees, options.fov, aspect_ratio);
        let distance = third_person.distance(attributes.map(Attributes::instances), view, offset);
        eye - direction * f64::from(distance)
    };
    let placed = Transform {
        translation: if death_ended {
            camera.translation
        } else {
            position.as_vec3()
        },
        rotation: orientation(yaw, pitch),
        ..Transform::IDENTITY
    };
    camera.set_if_neq(placed);
    player_transform.set_if_neq(Transform::from_translation(frame_position.as_vec3()));
    if !death_ended && let Some(mut origin) = origin {
        origin.set_if_neq(CameraOrigin::of(position));
    }

    let fov = fov_degrees.to_radians();
    if let Projection::Perspective(perspective) = projection.as_ref()
        && perspective.fov != fov
        && let Projection::Perspective(perspective) = projection.as_mut()
    {
        perspective.fov = fov;
    }
}

fn detect_camera_medium(
    options: Res<FovOptions>,
    blocks: Res<Blocks>,
    store: Res<ColumnStore>,
    origin: Res<CameraOrigin>,
    camera: Single<(&Transform, &Projection, &mut CameraMedium), With<PlayerCamera>>,
) {
    let (transform, projection, mut medium) = camera.into_inner();
    let aspect_ratio = match projection {
        Projection::Perspective(perspective) => perspective.aspect_ratio,
        _ => 1.0,
    };
    let rotation = transform.rotation.as_dquat();
    let frame = NearPlaneFrame {
        position: origin.eye(),
        forward: rotation * DVec3::NEG_Z,
        up: rotation * DVec3::Y,
        left: rotation * DVec3::NEG_X,
        option_fov_degrees: options.fov,
        aspect_ratio,
    };
    let detected = medium::detect_medium(&blocks, frame, |pos| store.block_or_air(pos));
    medium.set_if_neq(detected);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_attribute_key::{AttributeBases, TypeBase};
    use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
    use mcrs_minecraft_entity_attribute::AttributeInstances;
    use mcrs_minecraft_motion_state::Rotation;
    use mcrs_minecraft_pose::Pose;

    #[test]
    fn zoom_halves_its_way_to_target_when_sprint_starts_while_flying() {
        let options = FovOptions::default();
        let flying = Motion {
            flying: true,
            movement_speed: movement_speed(None, Sprint { active: false }),
        };
        let sprinting = Motion {
            flying: true,
            movement_speed: movement_speed(None, Sprint { active: true }),
        };
        let walking_speed = AbilitySpeeds::default().walking;
        let start = target_zoom(flying, walking_speed, options.effect_scale);
        assert!((start - 1.1).abs() < 1e-6, "flying alone is {start}");
        let target = target_zoom(sprinting, walking_speed, options.effect_scale);
        let mut filters = ViewFilters {
            eye: Ticked::new(local_dimensions(None, None).eye_height),
            zoom: Ticked::new(start),
        };
        for expected in [82.775, 85.6625, 87.10625, 87.828125, 88.18906] {
            filters.tick(local_dimensions(None, None).eye_height, target);
            let fov = f32::from(options.fov) * filters.zoom.current;
            assert!((fov - expected).abs() < 1e-4, "{fov} != {expected}");
        }
        let between = field_of_view(options, filters.zoom, 0.25, None, CameraMedium::Air);
        assert!(
            (between - 87.918_36).abs() < 1e-3,
            "a quarter of the way from 87.828125 to 88.18906 is {between}"
        );
    }

    #[test]
    fn dying_narrows_the_field_of_view_by_the_effect_scale() {
        let zoom = Ticked::new(1.0);
        let cases = [(1.0, 65.0), (0.5, 67.4), (0.0, 70.0)];
        for (effect_scale, expected) in cases {
            let options = FovOptions {
                fov: 70,
                effect_scale,
            };
            let fov = field_of_view(options, zoom, 0.0, Some(20), CameraMedium::Air);
            assert!((fov - expected).abs() < 0.1, "{effect_scale}: {fov}");
            assert_eq!(
                field_of_view(options, zoom, 0.0, None, CameraMedium::Air),
                70.0
            );
        }
    }

    #[test]
    fn the_eye_filter_moves_half_of_the_way_to_the_eye_height_of_a_crouch() {
        let mut motion = LocalMotion::default();
        let standing = local_dimensions(Some(&motion), None).eye_height;
        motion.pose = Pose::Crouching;
        let crouching = local_dimensions(Some(&motion), None).eye_height;
        let mut eye = Ticked::new(standing);
        for expected in [0.175, 0.0875, 0.04375] {
            approach(&mut eye, crouching);
            let step = eye.previous - eye.current;
            assert!((step - expected).abs() < 1e-5, "{step} != {expected}");
        }
        let mut world = World::new();
        let player = world.spawn_empty().id();
        const DOUBLED: &[TypeBase] = &[TypeBase {
            attribute: Attribute::Scale,
            base: 2.0,
        }];
        let bases = AttributeBases::new(&[], DOUBLED);
        spawn_attributes(
            world.commands().entity(player),
            AttributeInstances::new(bases),
        );
        world.flush();
        let attributes = world.get::<Attributes>(player);
        assert_eq!(local_dimensions(Some(&motion), attributes).eye_height, 2.54);
    }

    #[test]
    fn the_camera_looks_along_the_facing_vector() {
        for (yaw, pitch) in [
            (0.0, 0.0),
            (-139.9493, 8.099984),
            (90.0, -30.0),
            (180.0, 45.0),
            (-90.0, 90.0),
            (45.0, -90.0),
        ] {
            let rotation = Rotation::new(yaw, pitch);
            let view = orientation(rotation.yaw(), rotation.pitch()) * Vec3::NEG_Z;
            let facing = look_direction(yaw, pitch);
            assert!(
                view.abs_diff_eq(facing, 1e-5),
                "({yaw}, {pitch}): {view:?} != {facing:?}"
            );
        }
    }

    fn press_f5(app: &mut App) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F5);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::F5);
        keys.clear();
    }

    #[test]
    fn the_perspective_key_steps_the_mode_in_the_tick_and_a_screen_discards_the_presses() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .add_plugins(CameraPlugin)
            .insert_resource(CursorFocus::World);
        let mode = |app: &App| *app.world().resource::<CameraMode>();
        press_f5(&mut app);
        assert_eq!(mode(&app), CameraMode::FirstPerson, "applied in the tick");
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(mode(&app), CameraMode::ThirdPersonBack);
        press_f5(&mut app);
        press_f5(&mut app);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            mode(&app),
            CameraMode::FirstPerson,
            "two presses, two steps"
        );
        press_f5(&mut app);
        app.insert_resource(CursorFocus::Interface);
        app.update();
        press_f5(&mut app);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(mode(&app), CameraMode::FirstPerson);
    }
}
