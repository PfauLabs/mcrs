use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_local_player::SwingTrigger;
use mcrs_minecraft_client_player::{
    LocalMotion, LocalPlayerBody, LocalPlayerTick, PreviousPosition,
};
use mcrs_minecraft_client_session::{InSession, Player};
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_entity_visual::{CameraEntity, CameraMode, host_living_entity};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_view::{EntitySlotSystems, EntityViews, FramePosed};
use mcrs_minecraft_entity_visual::{
    ClientEntityTick, DEFAULT_SWING_DURATION, Living, Motion, PacketPath, Placement,
    PlayerPoseTicks, Rotation, SyncedData,
};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_network::join::ServerProfile;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLogin, ClientboundPlayerPosition,
};
use mcrs_minecraft_protocol_field::Hand;

#[derive(Resource, Default)]
struct PendingBodySnap(bool);

pub struct LocalPlayerBodyPlugin;

impl Plugin for LocalPlayerBodyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingBodySnap>()
            .add_message::<SwingTrigger>()
            .add_observer(spawn_local_player_body)
            .add_observer(mark_body_snap_on_teleport)
            .add_systems(
                FixedUpdate,
                (feed_local_player_tick, apply_local_player_swing)
                    .after(LocalPlayerTick)
                    .before(ClientEntityTick),
            )
            .add_systems(
                PostUpdate,
                place_local_player_body.before(EntitySlotSystems),
            );
    }
}

fn mark_body_snap_on_teleport(
    _event: On<Received<ClientboundPlayerPosition>>,
    mut pending: ResMut<PendingBodySnap>,
) {
    pending.0 = true;
}

fn spawn_local_player_body(
    event: On<Received<ClientboundLogin>>,
    profiles: Query<&ServerProfile>,
    bodies: Query<(), With<LocalPlayerBody>>,
    mut commands: Commands,
) {
    if !bodies.is_empty() {
        return;
    }
    let Some(host) = profiles.get(event.entity).ok().and_then(|profile| {
        host_living_entity(EntityType::Player, profile.id, Placement::default())
    }) else {
        return;
    };
    commands.spawn((
        host,
        PlayerPoseTicks::default(),
        LocalPlayerBody,
        CameraEntity,
        EntityViews(0),
        FramePosed,
        InSession(event.entity),
    ));
}

#[must_use]
fn views_of(mode: CameraMode, data: &SyncedData, game_mode: GameMode) -> EntityViews {
    let drawn = !mode.is_first_person() || data.pose == Pose::Sleeping;
    let hidden = data.is_invisible() && game_mode != GameMode::Spectator;
    if !drawn || hidden {
        EntityViews(0)
    } else {
        EntityViews::WORLD
    }
}

fn sync_body_data(source: &SyncedData, mut data: Mut<'_, SyncedData>) {
    data.reborrow()
        .map_unchanged(|data| &mut data.pose)
        .set_if_neq(source.pose);
    data.reborrow()
        .map_unchanged(|data| &mut data.health)
        .set_if_neq(source.health);
    data.reborrow()
        .map_unchanged(|data| &mut data.shared_flags)
        .set_if_neq(source.shared_flags);
    data.reborrow()
        .map_unchanged(|data| &mut data.living_flags)
        .set_if_neq(source.living_flags);
    data.reborrow()
        .map_unchanged(|data| &mut data.scale)
        .set_if_neq(source.scale);
    data.reborrow()
        .map_unchanged(|data| &mut data.air_supply)
        .set_if_neq(source.air_supply);
}

fn feed_local_player_tick(
    mut pending_snap: Option<ResMut<PendingBodySnap>>,
    mut last_tick_pos: Local<Option<DVec3>>,
    player: Single<
        (
            &PhysicsTransform,
            &PreviousPosition,
            &SyncedData,
            Option<&LocalMotion>,
        ),
        With<Player>,
    >,
    body: Single<
        (&mut Motion, &mut Living, &mut SyncedData),
        (With<LocalPlayerBody>, Without<Player>),
    >,
) {
    let (transform, previous, source, local_motion) = player.into_inner();
    let (mut motion, mut living, data) = body.into_inner();
    let yaw = transform.rotation.yaw();
    let pitch = transform.rotation.pitch();
    let flagged = pending_snap
        .as_deref_mut()
        .is_some_and(|pending| core::mem::take(&mut pending.0));
    let teleported =
        flagged || last_tick_pos.is_some_and(|prev| prev.distance_squared(**previous) > 4.0);
    *last_tick_pos = Some(transform.translation);
    motion.snap(Placement::new(**previous, yaw, pitch));
    motion.start(
        Some(PacketPath::Linear(transform.translation)),
        Some(Rotation { yaw, pitch }),
        1,
    );
    if let Some(local_motion) = local_motion {
        motion.in_water = local_motion.0.body.in_water;
    }
    if teleported {
        living.body_yaw = yaw;
        living.previous_body_yaw = yaw;
        living.head_yaw = yaw;
        living.previous_head_yaw = yaw;
    } else if living.head_yaw != yaw {
        living.head_yaw = yaw;
    }
    sync_body_data(source, data);
}

fn apply_local_player_swing(
    mut swings: MessageReader<SwingTrigger>,
    mut bodies: Query<&mut Living, With<LocalPlayerBody>>,
) {
    let mut last = None;
    for trigger in swings.read() {
        last = Some(trigger.hand);
    }
    let Some(hand) = last else {
        return;
    };
    for mut living in &mut bodies {
        living.swing(hand == Hand::Off, DEFAULT_SWING_DURATION);
    }
}

fn place_local_player_body(
    time: Res<Time<Fixed>>,
    mode: Res<CameraMode>,
    player: Single<
        (
            &PhysicsTransform,
            &PreviousPosition,
            &SyncedData,
            Option<&PlayerGameMode>,
        ),
        With<Player>,
    >,
    body: Single<
        (&mut Motion, &mut SyncedData, &mut EntityViews),
        (With<LocalPlayerBody>, Without<Player>),
    >,
) {
    let (transform, previous, source, game_mode) = player.into_inner();
    let (mut motion, data, mut views) = body.into_inner();
    let yaw = transform.rotation.yaw();
    let placement = Placement::new(
        previous.lerp(transform.translation, time.overstep_fraction_f64()),
        yaw,
        transform.rotation.pitch(),
    );
    if motion.current != placement {
        motion.current = placement;
    }
    sync_body_data(source, data);
    views.set_if_neq(views_of(
        *mode,
        source,
        game_mode.map(|mode| mode.0).unwrap_or_default(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use mcrs_minecraft_client_camera::{CameraPlugin, FovOptions, PlayerCamera};
    use mcrs_minecraft_client_column_cache::ColumnStore;
    use mcrs_minecraft_client_player::player_at;
    use mcrs_minecraft_engine_entity_visual::EntityTickPlugin;
    use mcrs_minecraft_protocol::uuid::Uuid;

    fn app_with_body() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<Time<Fixed>>()
            .init_resource::<CameraMode>()
            .add_plugins(EntityTickPlugin::<ColumnStore>::default())
            .add_systems(FixedUpdate, feed_local_player_tick.before(ClientEntityTick))
            .add_systems(PostUpdate, place_local_player_body);
        let player = app
            .world_mut()
            .spawn((
                player_at(DVec3::new(10.0, 64.0, -3.0), 90.0, 15.0),
                SyncedData::default(),
            ))
            .id();
        let body = app
            .world_mut()
            .spawn((
                host_living_entity(EntityType::Player, Uuid::default(), Placement::default())
                    .unwrap(),
                PlayerPoseTicks::default(),
                LocalPlayerBody,
                EntityViews(0),
            ))
            .id();
        (app, player, body)
    }

    #[test]
    fn the_body_draws_in_third_person_at_the_player_and_hides_in_first_person() {
        let (mut app, _, body) = app_with_body();
        let views = |app: &App| app.world().get::<EntityViews>(body).copied();
        app.world_mut().run_schedule(FixedUpdate);
        app.update();
        assert_eq!(views(&app), Some(EntityViews(0)));
        for (mode, expected) in [
            (CameraMode::ThirdPersonBack, EntityViews::WORLD),
            (CameraMode::ThirdPersonFront, EntityViews::WORLD),
            (CameraMode::FirstPerson, EntityViews(0)),
        ] {
            *app.world_mut().resource_mut::<CameraMode>() = mode;
            app.update();
            assert_eq!(views(&app), Some(expected), "{mode:?}");
        }
        let motion = app.world().get::<Motion>(body).unwrap();
        assert_eq!(motion.current.position, DVec3::new(10.0, 64.0, -3.0));
        assert_eq!(motion.current.yaw, 90.0);
        assert_eq!(motion.current.pitch, 15.0);
        assert_eq!(app.world().get::<Living>(body).unwrap().head_yaw, 90.0);
    }

    #[test]
    fn the_body_walks_with_the_player_and_its_yaw_lags_behind_the_head() {
        let (mut app, player, body) = app_with_body();
        let walk_speed = |app: &App| app.world().get::<Living>(body).unwrap().walk.speed;
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(walk_speed(&app), 0.0);
        let mut from = DVec3::new(10.0, 64.0, -3.0);
        for _ in 0..4 {
            app.world_mut().despawn(player);
            let next = app
                .world_mut()
                .spawn((player_at(from, 90.0, 15.0), SyncedData::default()))
                .id();
            from += DVec3::X * 0.2;
            app.world_mut()
                .get_mut::<PhysicsTransform>(next)
                .unwrap()
                .translation = from;
            app.world_mut().run_schedule(FixedUpdate);
        }
        let living = app.world().get::<Living>(body).unwrap();
        assert!(living.walk.speed > 0.0);
        assert!(living.walk.position > 0.0);
        assert!((living.body_yaw - 90.0).abs() <= 50.0);
        assert_eq!(living.head_yaw, 90.0);
        assert_ne!(living.body_yaw, living.head_yaw);
    }

    #[test]
    fn the_body_draws_by_the_mode_the_sleep_the_invisibility_and_the_game_mode() {
        use CameraMode::{FirstPerson, ThirdPersonBack};
        let cases = [
            (
                ThirdPersonBack,
                0x20,
                Pose::Standing,
                GameMode::Survival,
                false,
            ),
            (
                ThirdPersonBack,
                0x20,
                Pose::Standing,
                GameMode::Spectator,
                true,
            ),
            (ThirdPersonBack, 0, Pose::Standing, GameMode::Survival, true),
            (FirstPerson, 0, Pose::Standing, GameMode::Survival, false),
            (FirstPerson, 0, Pose::Sleeping, GameMode::Survival, true),
            (FirstPerson, 0x20, Pose::Sleeping, GameMode::Survival, false),
        ];
        for (mode, flags, pose, game_mode, drawn) in cases {
            let (mut app, player, body) = app_with_body();
            *app.world_mut().resource_mut::<CameraMode>() = mode;
            app.world_mut()
                .entity_mut(player)
                .insert(PlayerGameMode(game_mode));
            let mut data = app.world_mut().get_mut::<SyncedData>(player).unwrap();
            data.shared_flags = flags;
            data.pose = pose;
            app.update();
            let expected = if drawn {
                EntityViews::WORLD
            } else {
                EntityViews(0)
            };
            assert_eq!(
                app.world().get::<EntityViews>(body),
                Some(&expected),
                "{mode:?} {flags:#x} {pose:?} {game_mode:?}"
            );
        }
    }

    #[test]
    fn dying_for_twenty_ticks_brings_the_projection_to_the_death_zoom() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .add_plugins((
                CameraPlugin,
                EntityTickPlugin::<ColumnStore>::default(),
                LocalPlayerBodyPlugin,
            ))
            .insert_resource(FovOptions {
                fov: 70,
                effect_scale: 1.0,
            });
        let player = app
            .world_mut()
            .spawn((
                player_at(DVec3::new(0.0, 64.0, 0.0), 0.0, 0.0),
                SyncedData::default(),
            ))
            .id();
        app.world_mut().spawn((
            host_living_entity(EntityType::Player, Uuid::default(), Placement::default()).unwrap(),
            LocalPlayerBody,
            EntityViews(0),
        ));
        let field_of_view_degrees = |app: &mut App| {
            let mut cameras = app
                .world_mut()
                .query_filtered::<&Projection, With<PlayerCamera>>();
            match cameras.single(app.world()).unwrap() {
                Projection::Perspective(perspective) => perspective.fov.to_degrees(),
                other => panic!("the player camera has a perspective projection, not {other:?}"),
            }
        };
        app.world_mut().run_schedule(FixedUpdate);
        app.update();
        let alive = field_of_view_degrees(&mut app);
        assert!((alive - 70.0).abs() < 1e-3, "{alive}");

        app.world_mut()
            .get_mut::<SyncedData>(player)
            .unwrap()
            .health = 0.0;
        app.update();
        for _ in 0..20 {
            app.world_mut().run_schedule(FixedUpdate);
            app.update();
        }
        let dying = field_of_view_degrees(&mut app);
        assert!((dying - 65.0).abs() < 0.01, "{dying}");
    }

    #[test]
    fn full_synced_data_and_in_water_mirror_onto_local_player_body() {
        let (mut app, player, body) = app_with_body();
        let mut local_state = mcrs_minecraft_player_motion_state::PlayerState::default();
        local_state.body.in_water = true;
        app.world_mut()
            .entity_mut(player)
            .insert(LocalMotion(local_state));
        {
            let mut source = app.world_mut().get_mut::<SyncedData>(player).unwrap();
            source.shared_flags = 0x13;
            source.living_flags = 0x05;
            source.scale = 1.75;
            source.air_supply = 120;
        }
        app.world_mut().run_schedule(FixedUpdate);
        app.update();

        let body_data = app.world().get::<SyncedData>(body).unwrap();
        assert_eq!(body_data.shared_flags, 0x13);
        assert_eq!(body_data.living_flags, 0x05);
        assert_eq!(body_data.scale, 1.75);
        assert_eq!(body_data.air_supply, 120);
        assert!(app.world().get::<Motion>(body).unwrap().in_water);

        app.world_mut()
            .get_mut::<LocalMotion>(player)
            .unwrap()
            .0
            .body
            .in_water = false;
        app.world_mut().run_schedule(FixedUpdate);
        assert!(!app.world().get::<Motion>(body).unwrap().in_water);
    }

    #[test]
    fn teleporting_mid_session_snaps_local_player_body_yaw_immediately() {
        let (mut app, player, body) = app_with_body();
        app.world_mut().run_schedule(FixedUpdate);
        let target = DVec3::new(30.0, 90.0, -10.0);
        *app.world_mut().get_mut::<PreviousPosition>(player).unwrap() =
            PreviousPosition::new(target);
        {
            let mut transform = app.world_mut().get_mut::<PhysicsTransform>(player).unwrap();
            transform.translation = target;
            transform.rotation = mcrs_minecraft_engine_entity::Rotation::new(-90.0, 5.0);
        }
        app.world_mut().run_schedule(PostUpdate);
        app.world_mut().run_schedule(FixedUpdate);
        let living = app.world().get::<Living>(body).unwrap();
        assert_eq!(living.head_yaw, -90.0);
        assert_eq!(
            living.body_yaw, -90.0,
            "3P body_yaw must snap to teleported facing instead of lagging sideways"
        );
    }

    #[test]
    fn swimming_pose_advances_local_player_body_swim_amount() {
        let (mut app, player, body) = app_with_body();
        {
            let mut source = app.world_mut().get_mut::<SyncedData>(player).unwrap();
            source.pose = Pose::Swimming;
            source.set_swimming(true);
        }
        for _ in 0..12 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let pose_ticks = app.world().get::<PlayerPoseTicks>(body).unwrap();
        assert!(
            pose_ticks.swim_amount >= 0.99,
            "local player body swim_amount must ramp to 1.0 when swimming, got {}",
            pose_ticks.swim_amount
        );
        assert_eq!(
            app.world().get::<SyncedData>(body).unwrap().pose,
            Pose::Swimming
        );
    }
}
