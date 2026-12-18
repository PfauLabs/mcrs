use crate::camera_distance::{self, NEAR_PLANE, ThirdPerson, View, VisualShapes};
use bevy::camera::CameraUpdateSystems;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::Msaa;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_options::{ClientOptions, VIEW_DISTANCE_DEFAULT};
use mcrs_minecraft_client_player::{
    LocalMotion, LocalPlayerBody, LocalPlayerTick, PreviousPosition, Sprint, eye_height,
};
use mcrs_minecraft_client_session::{
    ChunkCacheRadius, JoinedGame, Player, RequestedViewDistance, look_direction,
};
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_entity_visual::CameraMode;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_visual::{Living, SyncedData};
use mcrs_minecraft_fog::CameraMedium;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_numeric::lerp;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundHurtAnimation;
use mcrs_minecraft_render_frame::{ActiveCameraMedium, CameraOrigin, CameraWorldPosition};
use mcrs_minecraft_render_terrain::RenderDistance;

const DEFAULT_WALKING_SPEED: f32 = 0.1;
const BASE_MOVEMENT_SPEED: f32 = 0.1;
const SPRINT_SPEED_MODIFIER: f32 = 0.3;
const MIN_MOVEMENT_SPEED: f64 = 0.0;
const MAX_MOVEMENT_SPEED: f64 = 1024.0;
const FLYING_MODIFIER: f32 = 1.1;
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 1.5;
const DEATH_ZOOM_TICKS: f32 = 20.0;
const SUBMERGED_FOV_FACTOR: f32 = 60.0 / 70.0;
const BLOCKS_PER_CHUNK_OF_RENDER_DISTANCE: f32 = 64.0;
const CLOUD_RANGE: u8 = 128;
const BLOCKS_PER_CHUNK_OF_CLOUD_RANGE: f32 = 16.0;
const HURT_DURATION_TICKS: u32 = 10;
const MAX_DAMAGE_TILT_DEGREES: f32 = 14.0;
const BOB_WALK_SCALE: f32 = 0.6;
const BOB_MAX_STEP: f32 = 2.0;
const BOB_MAX_AMPLITUDE: f32 = 0.1;
const BOB_SMOOTHING: f32 = 0.4;
const BOB_ROLL_DEGREES: f32 = 3.0;
const BOB_PITCH_DEGREES: f32 = 5.0;

pub struct CameraPlugin;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorFocus {
    #[default]
    Interface,
    World,
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerspectiveKeyBind(pub Option<KeyCode>);

impl Default for PerspectiveKeyBind {
    fn default() -> Self {
        Self(Some(KeyCode::F5))
    }
}

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FovOptions>()
            .init_resource::<CameraFeelOptions>()
            .init_resource::<DamageTiltState>()
            .init_resource::<ActiveCameraMedium>()
            .init_resource::<CameraWorldPosition>()
            .init_resource::<CursorFocus>()
            .init_resource::<VisualShapes>()
            .init_resource::<CameraMode>()
            .init_resource::<PerspectiveKeyBind>()
            .init_resource::<PerspectivePresses>()
            .insert_resource(RenderDistance(VIEW_DISTANCE_DEFAULT))
            .register_required_components::<Player, Transform>()
            .add_observer(on_local_hurt_animation)
            .add_systems(Startup, spawn_camera)
            .add_systems(
                Update,
                (
                    count_perspective_press
                        .run_if(perspective_key_just_pressed)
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

#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct CameraFeelOptions {
    pub view_bobbing: bool,
    pub damage_tilt: f32,
}

impl Default for CameraFeelOptions {
    fn default() -> Self {
        let options = ClientOptions::default();
        Self {
            view_bobbing: options.view_bobbing,
            damage_tilt: options.damage_tilt,
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct DamageTiltState {
    pub hurt_ticks: u32,
    pub previous_hurt_ticks: u32,
    pub hurt_yaw: f32,
    last_health: Option<f32>,
}

impl DamageTiltState {
    pub fn trigger(&mut self, hurt_yaw_degrees: f32) {
        self.hurt_ticks = HURT_DURATION_TICKS;
        self.previous_hurt_ticks = HURT_DURATION_TICKS;
        self.hurt_yaw = if hurt_yaw_degrees.is_finite() {
            hurt_yaw_degrees
        } else {
            0.0
        };
    }

    fn observe_health(&mut self, health: Option<f32>) {
        if let Some(current) = health {
            if self.last_health.is_some_and(|prev| current < prev) && self.hurt_ticks == 0 {
                self.trigger(0.0);
            }
            self.last_health = Some(current);
        }
    }

    fn tick(&mut self) {
        self.previous_hurt_ticks = self.hurt_ticks;
        self.hurt_ticks = self.hurt_ticks.saturating_sub(1);
    }

    #[must_use]
    fn rotation(&self, partial_tick: f32, scale: f32) -> Quat {
        if !scale.is_finite()
            || scale <= 0.0
            || (self.hurt_ticks == 0 && self.previous_hurt_ticks == 0)
        {
            return Quat::IDENTITY;
        }
        let scale = scale.clamp(0.0, 1.0);
        let prev = self.previous_hurt_ticks as f32;
        let curr = self.hurt_ticks as f32;
        let remaining = (prev + (curr - prev) * partial_tick).max(0.0);
        let progress = (remaining / HURT_DURATION_TICKS as f32).clamp(0.0, 1.0);
        let angle = (progress * progress * core::f32::consts::PI).sin()
            * MAX_DAMAGE_TILT_DEGREES.to_radians()
            * scale;
        if angle.abs() <= 1e-6 {
            return Quat::IDENTITY;
        }
        let safe_yaw = if self.hurt_yaw.is_finite() {
            self.hurt_yaw
        } else {
            0.0
        };
        let yaw = safe_yaw.to_radians();
        Quat::from_rotation_y(-yaw) * Quat::from_rotation_z(-angle) * Quat::from_rotation_y(yaw)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct ViewBob {
    walk_dist: f32,
    previous_walk_dist: f32,
    amplitude: f32,
    previous_amplitude: f32,
    last_xz: Option<DVec2>,
}

impl ViewBob {
    fn tick(&mut self, translation: DVec3, grounded: bool) {
        if !translation.is_finite() {
            return;
        }
        let xz = DVec2::new(translation.x, translation.z);
        let raw_step = self.last_xz.map_or(0.0, |prev| xz.distance(prev) as f32);
        let step = if raw_step > BOB_MAX_STEP {
            0.0
        } else {
            raw_step
        };
        self.last_xz = Some(xz);
        self.previous_walk_dist = self.walk_dist;
        self.previous_amplitude = self.amplitude;
        let target = if grounded {
            self.walk_dist += step * BOB_WALK_SCALE;
            step.min(BOB_MAX_AMPLITUDE)
        } else {
            0.0
        };
        self.amplitude += (target - self.amplitude) * BOB_SMOOTHING;
    }

    #[must_use]
    fn local_effect(&self, partial_tick: f32, enabled: bool) -> (Vec3, Quat) {
        if !enabled {
            return (Vec3::ZERO, Quat::IDENTITY);
        }
        let amp =
            self.previous_amplitude + (self.amplitude - self.previous_amplitude) * partial_tick;
        if amp <= 1e-6 {
            return (Vec3::ZERO, Quat::IDENTITY);
        }
        let dist =
            self.previous_walk_dist + (self.walk_dist - self.previous_walk_dist) * partial_tick;
        let phase = -dist * core::f32::consts::PI;
        let sin_p = phase.sin();
        let cos_p = phase.cos();
        let offset = Vec3::new(-sin_p * amp * 0.5, (cos_p * amp).abs(), 0.0);
        let roll = Quat::from_rotation_z(-(sin_p * amp * BOB_ROLL_DEGREES).to_radians());
        let pitch = Quat::from_rotation_x(
            -(((phase - 0.2).cos() * amp).abs() * BOB_PITCH_DEGREES).to_radians(),
        );
        (offset, roll * pitch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Smoothed {
    current: f32,
    previous: f32,
}

impl Smoothed {
    fn settled(value: f32) -> Self {
        Self {
            current: value,
            previous: value,
        }
    }

    fn approach(&mut self, target: f32) {
        self.previous = self.current;
        self.current += (target - self.current) * 0.5;
    }

    fn clamp(&mut self, min: f32, max: f32) {
        self.current = self.current.clamp(min, max);
    }

    #[must_use]
    fn at(self, partial_tick: f32) -> f32 {
        self.previous + (self.current - self.previous) * partial_tick
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewFilters {
    eye: Smoothed,
    zoom: Smoothed,
}

impl ViewFilters {
    fn tick(&mut self, eye_height: f32, target_zoom: f32) {
        self.eye.approach(eye_height);
        self.zoom.approach(target_zoom);
        self.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }
}

#[derive(Component, Debug, Default)]
struct CameraFilters {
    view: Option<ViewFilters>,
    bob: ViewBob,
}

impl CameraFilters {
    fn get_or_settle(&mut self, eye_height: f32, target_zoom: f32) -> &mut ViewFilters {
        self.view.get_or_insert(ViewFilters {
            eye: Smoothed::settled(eye_height),
            zoom: Smoothed::settled(target_zoom),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Motion {
    flying: bool,
    sprinting: bool,
}

#[must_use]
fn movement_speed(sprinting: bool) -> f32 {
    let mut speed = f64::from(BASE_MOVEMENT_SPEED);
    if sprinting {
        speed *= 1.0 + f64::from(SPRINT_SPEED_MODIFIER);
    }
    speed.clamp(MIN_MOVEMENT_SPEED, MAX_MOVEMENT_SPEED) as f32
}

#[must_use]
fn target_zoom(motion: Motion, walking_speed: f32, effect_scale: f32) -> f32 {
    let mut modifier = 1.0;
    if motion.flying {
        modifier *= FLYING_MODIFIER;
    }
    if walking_speed != 0.0 {
        modifier *= (movement_speed(motion.sprinting) / walking_speed + 1.0) / 2.0;
    }
    1.0 + (modifier - 1.0) * effect_scale
}

#[must_use]
fn field_of_view(
    options: FovOptions,
    zoom: Smoothed,
    partial_tick: f32,
    death_time: Option<u32>,
    medium: CameraMedium,
) -> f32 {
    let mut fov = f32::from(options.fov) * zoom.at(partial_tick);
    if let Some(death_time) = death_time {
        let elapsed = u16::try_from(death_time).unwrap_or(u16::MAX);
        let ticks = (f32::from(elapsed) + partial_tick).min(DEATH_ZOOM_TICKS);
        let zoom_out = (1.0 - 500.0 / (ticks + 500.0)) * 2.0 + 1.0;
        fov /= lerp(options.effect_scale, 1.0, zoom_out);
    }
    if matches!(medium, CameraMedium::Water | CameraMedium::Lava) {
        fov *= lerp(options.effect_scale, 1.0, SUBMERGED_FOV_FACTOR);
    }
    fov
}

#[must_use]
fn death_time(body: &Query<(&Living, &SyncedData), With<LocalPlayerBody>>) -> Option<u32> {
    let (living, data) = body.single().ok()?;
    data.is_dying().then_some(living.death_time)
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
    motion.is_some_and(|motion| motion.0.flight0)
}

fn walking_speed(abilities: Option<&Abilities>) -> f32 {
    abilities.map_or(DEFAULT_WALKING_SPEED, |abilities| abilities.walking_speed)
}

#[derive(Resource, Default, PartialEq, Eq)]
struct PerspectivePresses(u32);

fn perspective_key_just_pressed(
    keys: Res<ButtonInput<KeyCode>>,
    bind: Option<Res<PerspectiveKeyBind>>,
) -> bool {
    bind.map_or(Some(KeyCode::F5), |bind| bind.0)
        .is_some_and(|code| keys.just_pressed(code))
}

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

fn on_local_hurt_animation(
    event: On<Received<ClientboundHurtAnimation>>,
    connections: Query<&JoinedGame>,
    mut damage_tilt: ResMut<DamageTiltState>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if connections
        .get(event.entity)
        .is_ok_and(|joined| joined.player_id == packet.entity_id.0)
    {
        damage_tilt.trigger(packet.yaw);
    }
}

fn grounded_walking(motion: Option<&LocalMotion>) -> bool {
    motion.is_none_or(|motion| {
        motion.0.body.flags.on_ground
            && !motion.0.flight0
            && !motion.0.swimming
            && !motion.0.body.in_water
    })
}

fn tick_camera(
    options: Res<FovOptions>,
    mut damage_tilt: ResMut<DamageTiltState>,
    player: Single<
        (
            &PhysicsTransform,
            Option<&LocalMotion>,
            Option<&Abilities>,
            &Sprint,
            Option<&Vitals>,
        ),
        With<Player>,
    >,
    mut filters: Single<&mut CameraFilters, With<PlayerCamera>>,
) {
    let (transform, motion, abilities, sprint, vitals) = *player;
    let eye = eye_height(motion);
    let flight = Motion {
        flying: flies(motion),
        sprinting: sprint.active,
    };
    let zoom = target_zoom(flight, walking_speed(abilities), options.effect_scale);
    filters.get_or_settle(eye, zoom).tick(eye, zoom);
    filters
        .bob
        .tick(transform.translation, grounded_walking(motion));
    damage_tilt.observe_health(vitals.map(|vitals| vitals.health));
    damage_tilt.tick();
}

fn place_camera(
    time: Res<Time<Fixed>>,
    options: Res<FovOptions>,
    feel: Res<CameraFeelOptions>,
    damage_tilt: Res<DamageTiltState>,
    player: Single<
        (
            &PhysicsTransform,
            &PreviousPosition,
            Option<&LocalMotion>,
            Option<&Abilities>,
            &Sprint,
            Option<&AttributeInstances>,
            &mut Transform,
        ),
        With<Player>,
    >,
    third_person: ThirdPerson,
    body: Query<(&Living, &SyncedData), With<LocalPlayerBody>>,
    camera: Single<
        (&mut CameraFilters, &mut Transform, &mut Projection),
        (With<PlayerCamera>, Without<Player>),
    >,
    medium: Option<Res<ActiveCameraMedium>>,
    origin: Option<ResMut<CameraOrigin>>,
    world_position: Option<ResMut<CameraWorldPosition>>,
) {
    let (current, previous, motion, abilities, sprint, instances, mut body_transform) =
        player.into_inner();
    let (mut filters, mut camera, mut projection) = camera.into_inner();
    let flight = Motion {
        flying: flies(motion),
        sprinting: sprint.active,
    };
    let view_filters = *filters.get_or_settle(
        eye_height(motion),
        target_zoom(flight, walking_speed(abilities), options.effect_scale),
    );
    let partial_tick = time.overstep_fraction();

    let frame_position = previous.lerp(current.translation, time.overstep_fraction_f64());
    let eye = frame_position + DVec3::Y * f64::from(view_filters.eye.at(partial_tick));
    let previous_medium = medium.map_or(CameraMedium::Air, |medium| medium.0);
    let fov_degrees = field_of_view(
        *options,
        view_filters.zoom,
        partial_tick,
        death_time(&body),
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
        let distance = third_person.distance(instances, view, offset);
        eye - direction * f64::from(distance)
    };
    if let Some(mut world_position) = world_position {
        world_position.set_if_neq(CameraWorldPosition(position));
    }
    let base_rotation = orientation(yaw, pitch);
    let (bob_offset, bob_rotation) = filters
        .bob
        .local_effect(partial_tick, feel.view_bobbing && mode.is_first_person());
    let tilt_rotation = damage_tilt.rotation(partial_tick, feel.damage_tilt);
    let visual_position = position + (base_rotation * bob_offset).as_dvec3();
    let placed = Transform {
        translation: visual_position.as_vec3(),
        rotation: base_rotation * tilt_rotation * bob_rotation,
        ..Transform::IDENTITY
    };
    camera.set_if_neq(placed);
    body_transform.set_if_neq(Transform::from_translation(frame_position.as_vec3()));
    if let Some(mut origin) = origin {
        origin.set_if_neq(CameraOrigin::of(visual_position));
    }

    let fov = fov_degrees.to_radians();
    if let Projection::Perspective(perspective) = projection.as_ref()
        && perspective.fov != fov
        && let Projection::Perspective(perspective) = projection.as_mut()
    {
        perspective.fov = fov;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_engine_entity::Rotation;
    use mcrs_minecraft_player_motion_state::PlayerState;
    use mcrs_minecraft_pose::Pose;

    #[test]
    fn zoom_halves_its_way_to_target_when_sprint_starts_while_flying() {
        let options = FovOptions::default();
        let flying = Motion {
            flying: true,
            sprinting: false,
        };
        let sprinting = Motion {
            flying: true,
            sprinting: true,
        };
        let walking_speed = DEFAULT_WALKING_SPEED;
        let start = target_zoom(flying, walking_speed, options.effect_scale);
        assert!((start - 1.1).abs() < 1e-6, "flying alone is {start}");
        let target = target_zoom(sprinting, walking_speed, options.effect_scale);
        let mut filters = ViewFilters {
            eye: Smoothed::settled(eye_height(None)),
            zoom: Smoothed::settled(start),
        };
        for expected in [82.775, 85.6625, 87.10625, 87.828125, 88.18906] {
            filters.tick(eye_height(None), target);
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
        let zoom = Smoothed::settled(1.0);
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
    fn underwater_fov_scales_with_previous_frame_medium() {
        let zoom = Smoothed::settled(1.0);
        for (medium, effect_scale, expected) in [
            (CameraMedium::Air, 1.0, 70.0),
            (CameraMedium::Water, 1.0, 60.0),
            (CameraMedium::Water, 0.5, 65.0),
            (CameraMedium::Water, 0.0, 70.0),
            (CameraMedium::Lava, 1.0, 60.0),
            (CameraMedium::Lava, 0.5, 65.0),
            (CameraMedium::PowderSnow, 1.0, 70.0),
        ] {
            let options = FovOptions {
                fov: 70,
                effect_scale,
            };
            let fov = field_of_view(options, zoom, 0.0, None, medium);
            assert!(
                (fov - expected).abs() < 1e-4,
                "{medium:?} scale={effect_scale}: got {fov}, expected {expected}"
            );
        }

        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .add_plugins(CameraPlugin);
        app.world_mut().spawn((
            Player,
            PhysicsTransform::default(),
            PreviousPosition::new(DVec3::ZERO),
            Sprint::default(),
        ));

        app.update();
        let camera_fov = |app: &mut App| -> f32 {
            let world = app.world_mut();
            let mut query = world.query_filtered::<&Projection, With<PlayerCamera>>();
            match query.single(world).unwrap() {
                Projection::Perspective(perspective) => perspective.fov.to_degrees(),
                _ => panic!("expected perspective projection"),
            }
        };
        assert!((camera_fov(&mut app) - 70.0).abs() < 1e-3);

        app.world_mut().resource_mut::<ActiveCameraMedium>().0 = CameraMedium::Water;
        app.update();
        assert!((camera_fov(&mut app) - 60.0).abs() < 1e-3);

        app.world_mut().resource_mut::<ActiveCameraMedium>().0 = CameraMedium::Lava;
        app.update();
        assert!((camera_fov(&mut app) - 60.0).abs() < 1e-3);

        app.world_mut().resource_mut::<ActiveCameraMedium>().0 = CameraMedium::PowderSnow;
        app.update();
        assert!((camera_fov(&mut app) - 70.0).abs() < 1e-3);
    }

    #[test]
    fn the_eye_filter_moves_half_of_the_way_to_the_eye_height_of_a_crouch() {
        let mut state = PlayerState::default();
        let standing = eye_height(Some(&LocalMotion(state)));
        state.pose = Pose::Crouching;
        let crouching = eye_height(Some(&LocalMotion(state)));
        let mut eye = Smoothed::settled(standing);
        for expected in [0.175, 0.0875, 0.04375] {
            eye.approach(crouching);
            let step = eye.previous - eye.current;
            assert!((step - expected).abs() < 1e-5, "{step} != {expected}");
        }
        state.attributes.scale = 2.0;
        assert_eq!(eye_height(Some(&LocalMotion(state))), 2.54);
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

    #[test]
    fn place_camera_preserves_exact_f64_world_position() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .init_resource::<CameraOrigin>()
            .add_plugins(CameraPlugin);

        let exact_eye_y = 65.0 + 8.0 / 9.0;
        let standing_eye = f64::from(eye_height(None));
        let feet = DVec3::new(0.5, exact_eye_y - standing_eye, 0.5);
        app.world_mut().spawn((
            Player,
            PhysicsTransform {
                translation: feet,
                ..Default::default()
            },
            PreviousPosition::new(feet),
            Sprint::default(),
        ));

        app.update();

        let world_pos = app.world().resource::<CameraWorldPosition>().0;
        let origin = *app.world().resource::<CameraOrigin>();
        let f32_reconstructed = f64::from(origin.section.y) * 16.0 + f64::from(origin.offset.y);
        assert!(
            f32_reconstructed < exact_eye_y,
            "f32 CameraOrigin loses precision at 65 + 8/9: {f32_reconstructed} vs {exact_eye_y}"
        );
        assert_eq!(
            world_pos.y,
            feet.y + standing_eye,
            "CameraWorldPosition must keep exact f64 eye height"
        );
        assert!(
            world_pos.y >= exact_eye_y - 1e-15,
            "world_pos.y={}",
            world_pos.y
        );
    }

    fn camera_transform(app: &mut App) -> Transform {
        let world = app.world_mut();
        let mut query = world.query_filtered::<&Transform, With<PlayerCamera>>();
        *query.single(world).unwrap()
    }

    #[test]
    fn camera_view_bobbing_and_damage_tilt_scale_with_options_and_preserve_f64_world_pos() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .init_resource::<CameraOrigin>()
            .add_plugins(CameraPlugin);

        let exact_eye_y = 65.0 + 8.0 / 9.0;
        let standing_eye = f64::from(eye_height(None));
        let mut feet = DVec3::new(0.5, exact_eye_y - standing_eye, 0.5);
        let mut state = PlayerState::new(feet);
        state.body.flags.on_ground = true;

        let player = app
            .world_mut()
            .spawn((
                Player,
                PhysicsTransform {
                    translation: feet,
                    ..Default::default()
                },
                PreviousPosition::new(feet),
                LocalMotion(state),
                Sprint::default(),
            ))
            .id();

        app.update();
        let rest_transform = camera_transform(&mut app);

        for _ in 0..4 {
            let prev = feet;
            feet.x += 0.22;
            *app.world_mut().get_mut::<PreviousPosition>(player).unwrap() =
                PreviousPosition::new(prev);
            app.world_mut()
                .get_mut::<PhysicsTransform>(player)
                .unwrap()
                .translation = feet;
            app.world_mut().run_schedule(FixedUpdate);
            app.update();
        }

        let bobbing_world_pos = app.world().resource::<CameraWorldPosition>().0;
        let bobbing_transform = camera_transform(&mut app);
        assert_eq!(bobbing_world_pos.y, feet.y + standing_eye);
        assert!(
            (bobbing_transform.translation.y - (feet.y + standing_eye) as f32).abs() > 1e-4
                || bobbing_transform
                    .rotation
                    .angle_between(rest_transform.rotation)
                    > 1e-4,
            "walking with view_bobbing=true must visibly bob camera transform"
        );

        app.world_mut()
            .resource_mut::<CameraFeelOptions>()
            .view_bobbing = false;
        app.update();
        let no_bob = camera_transform(&mut app);
        assert!((no_bob.translation.y - (feet.y + standing_eye) as f32).abs() < 1e-5);
        assert!(no_bob.rotation.angle_between(rest_transform.rotation) < 1e-5);

        app.world_mut()
            .resource_mut::<DamageTiltState>()
            .trigger(0.0);
        for _ in 0..3 {
            app.world_mut().run_schedule(FixedUpdate);
        }

        app.world_mut()
            .resource_mut::<CameraFeelOptions>()
            .damage_tilt = 1.0;
        app.update();
        let full_tilt = camera_transform(&mut app)
            .rotation
            .angle_between(rest_transform.rotation);
        assert!(full_tilt > 5.0_f32.to_radians());

        app.world_mut()
            .resource_mut::<CameraFeelOptions>()
            .damage_tilt = 0.5;
        app.update();
        let half_tilt = camera_transform(&mut app)
            .rotation
            .angle_between(rest_transform.rotation);
        assert!((half_tilt - full_tilt * 0.5).abs() < 1e-3);

        app.world_mut()
            .resource_mut::<CameraFeelOptions>()
            .damage_tilt = 0.0;
        app.update();
        let zero_tilt = camera_transform(&mut app)
            .rotation
            .angle_between(rest_transform.rotation);
        assert!(zero_tilt < 1e-5);
        assert_eq!(
            app.world().resource::<CameraWorldPosition>().0.y,
            feet.y + standing_eye
        );
    }

    #[test]
    fn non_finite_damage_tilt_and_bob_inputs_stay_finite() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut tilt = DamageTiltState::default();
            tilt.trigger(bad);
            assert!(tilt.hurt_yaw.is_finite());
            tilt.tick();
            tilt.tick();
            assert!(tilt.rotation(0.25, 1.0).is_finite());
            assert_eq!(tilt.rotation(0.25, bad), Quat::IDENTITY);
            tilt.hurt_yaw = bad;
            assert!(tilt.rotation(0.25, 1.0).is_finite());
        }

        let mut bob = ViewBob::default();
        bob.tick(DVec3::new(0.0, 64.0, 0.0), true);
        bob.tick(DVec3::new(0.2, 64.0, 0.0), true);
        let before = bob;
        for bad_pos in [
            DVec3::NAN,
            DVec3::INFINITY,
            DVec3::new(f64::NEG_INFINITY, 64.0, 0.0),
        ] {
            bob.tick(bad_pos, true);
            assert_eq!(bob, before);
            let (offset, rot) = bob.local_effect(0.5, true);
            assert!(offset.is_finite());
            assert!(rot.is_finite());
        }
    }
}
