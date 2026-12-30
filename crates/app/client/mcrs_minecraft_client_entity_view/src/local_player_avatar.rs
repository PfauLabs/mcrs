use bevy::prelude::*;
use mcrs_minecraft_client_player::{
    LocalMotion, LocalPlayerAvatar, LocalPlayerTick, PreviousPosition,
};
use mcrs_minecraft_client_session::{InSession, LocalPlayer, LocalPlayerSpawned};
use mcrs_minecraft_engine_entity::Riding;
use mcrs_minecraft_engine_entity_visual::{
    CameraEntity, CameraMode, HostOf, HostTick, host_living_entity,
};
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{Invisible, ShownHealth};
use mcrs_minecraft_entity_view::{EntitySlotSystems, EntityViews, FramePosed};
use mcrs_minecraft_entity_visual::{
    ClientEntityTick, DrawnAt, Living, Motion, PacketPath, TickRun,
};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
use mcrs_minecraft_network::join::ServerProfile;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;

pub struct LocalPlayerAvatarPlugin;

impl Plugin for LocalPlayerAvatarPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(spawn_local_player_avatar)
            .add_observer(on_local_player_spawned)
            .add_systems(
                FixedUpdate,
                feed_local_player_tick
                    .after(LocalPlayerTick)
                    .before(ClientEntityTick),
            )
            .add_systems(
                PostUpdate,
                place_local_player_avatar.before(EntitySlotSystems),
            );
    }
}

fn spawn_local_player_avatar(
    event: On<Received<ClientboundLogin>>,
    profiles: Query<&ServerProfile>,
    avatars: Query<(), With<LocalPlayerAvatar>>,
    mut commands: Commands,
) {
    if !avatars.is_empty() {
        return;
    }
    let Some(host) = profiles.get(event.entity).ok().and_then(|profile| {
        host_living_entity(EntityType::Player, profile.id, PhysicsTransform::default())
    }) else {
        return;
    };
    commands.spawn((
        host,
        LocalPlayerAvatar,
        CameraEntity,
        EntityViews(0),
        FramePosed,
        InSession(event.entity),
    ));
}

fn on_local_player_spawned(
    _: On<LocalPlayerSpawned>,
    mut living: Single<&mut Living, With<LocalPlayerAvatar>>,
) {
    living.hurt_time = 0;
    living.death_time = 0;
}

#[must_use]
fn views_of(
    mode: CameraMode,
    pose: Pose,
    invisible: Invisible,
    game_mode: GameMode,
) -> EntityViews {
    let drawn = !mode.is_first_person() || pose == Pose::Sleeping;
    let hidden = invisible.0 && game_mode != GameMode::Spectator;
    if !drawn || hidden {
        EntityViews(0)
    } else {
        EntityViews::WORLD
    }
}

fn feed_local_player_tick(
    player: Single<
        (
            Entity,
            &PhysicsTransform,
            &PreviousPosition,
            Option<&Riding>,
        ),
        With<LocalPlayer>,
    >,
    avatar: Single<
        (
            Entity,
            &mut DrawnAt,
            &mut Motion,
            &mut Living,
            &mut HostTick,
            Option<&HostOf>,
        ),
        (With<LocalPlayerAvatar>, Without<LocalPlayer>),
    >,
    mut commands: Commands,
) {
    let (player, transform, previous, riding) = player.into_inner();
    let (avatar, mut placed, mut motion, mut living, mut tick, host) = avatar.into_inner();
    if host != Some(&HostOf(player)) {
        commands.entity(avatar).insert(HostOf(player));
    }
    if living.death_ended() {
        tick.set_if_neq(HostTick::Stopped);
        return;
    }
    tick.set_if_neq(riding.map_or(HostTick::Alone, |riding| HostTick::After(riding.0)));
    let yaw = transform.rotation.yaw();
    let from = transform.with_translation(**previous);
    motion.previous = from;
    let started = motion.start(
        from,
        Some(PacketPath::Linear(transform.translation)),
        Some(transform.rotation.into()),
        1,
    );
    placed.set_if_neq(DrawnAt(started));
    if living.head_yaw != yaw {
        living.head_turn.start_within(yaw, 1);
    }
}

fn place_local_player_avatar(
    time: Res<Time<Fixed>>,
    mode: Res<CameraMode>,
    player: Single<
        (
            &PhysicsTransform,
            &PreviousPosition,
            &LocalMotion,
            &Health,
            Option<&Invisible>,
            Option<&PlayerGameMode>,
        ),
        With<LocalPlayer>,
    >,
    avatar: Single<
        (
            Entity,
            &mut DrawnAt,
            &Pose,
            &ShownHealth,
            &TickRun,
            &Living,
            &mut EntityViews,
        ),
        (With<LocalPlayerAvatar>, Without<LocalPlayer>),
    >,
    mut commands: Commands,
) {
    let (transform, previous, local, health, invisible, game_mode) = player.into_inner();
    let (avatar, mut placed, &pose, &shown, run, living, mut views) = avatar.into_inner();
    placed.set_if_neq(DrawnAt(transform.with_translation(previous.lerp(
        transform.translation,
        run.partial_tick(time.overstep_fraction_f64()),
    ))));
    if pose != local.0.pose {
        commands.entity(avatar).insert(local.0.pose);
    }
    let health = ShownHealth(health.state().health);
    if shown != health {
        commands.entity(avatar).insert(health);
    }
    views.set_if_neq(if living.death_ended() {
        EntityViews(0)
    } else {
        views_of(
            *mode,
            local.0.pose,
            invisible.copied().unwrap_or_default(),
            game_mode.map(|mode| mode.0).unwrap_or_default(),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use mcrs_minecraft_client_camera::{CameraPlugin, FovOptions, PlayerCamera};
    use mcrs_minecraft_client_column::Column;
    use mcrs_minecraft_client_column_cache::ColumnStore;
    use mcrs_minecraft_client_entity::ClientEntityPlugin;
    use mcrs_minecraft_client_local_player::local_player_plugin::LocalPlayerPlugin;
    use mcrs_minecraft_client_player::{ClientPlayerPlugin, PlayerLoad, player_at};
    use mcrs_minecraft_client_session_fixtures::{
        OWN_PLAYER, TestSession, login, spawn_info, stone_floor,
    };
    use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
    use mcrs_minecraft_core::{Look, RelativeFlags};
    use mcrs_minecraft_engine_entity_visual::EntityTickPlugin;
    use mcrs_minecraft_engine_health::{InitialHealth, spawn_health};
    use mcrs_minecraft_entity_kind::CORPSE_REMOVAL_TICKS;
    use mcrs_minecraft_entity_visual::ClientEntity;
    use mcrs_minecraft_motion_state::{Age, Rotation};
    use mcrs_minecraft_player_motion_state::PlayerState;
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol::uuid::Uuid;
    use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundDamageEvent, ClientboundPlayerPosition, ClientboundRespawn, ClientboundSetHealth,
    };
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::ColumnPos;

    fn spawn_player(app: &mut App, position: DVec3, yaw: f32, pitch: f32) -> Entity {
        let player = app
            .world_mut()
            .spawn((
                player_at(position, yaw, pitch),
                LocalMotion(PlayerState::default()),
            ))
            .id();
        give_health(app, player, 20.0);
        player
    }

    fn give_health(app: &mut App, player: Entity, health: f32) {
        let world = app.world_mut();
        spawn_health(world.commands().entity(player), InitialHealth::new(health));
        world.flush();
    }

    fn spawn_pig(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((
                ClientEntity {
                    network_id: 1,
                    uuid: Uuid::default(),
                },
                EntityType::Pig,
                PhysicsTransform::default(),
                Motion::new(PhysicsTransform::default(), DVec3::ZERO),
                Age::new(0),
            ))
            .id()
    }

    fn app_with_avatar() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<Time<Fixed>>()
            .init_resource::<CameraMode>()
            .add_plugins(EntityTickPlugin::<ColumnStore>::default())
            .add_systems(FixedUpdate, feed_local_player_tick.before(ClientEntityTick))
            .add_systems(PostUpdate, place_local_player_avatar);
        let player = spawn_player(&mut app, DVec3::new(10.0, 64.0, -3.0), 90.0, 15.0);
        let avatar = app
            .world_mut()
            .spawn((
                host_living_entity(
                    EntityType::Player,
                    Uuid::default(),
                    PhysicsTransform::default(),
                )
                .unwrap(),
                LocalPlayerAvatar,
                EntityViews(0),
            ))
            .id();
        (app, player, avatar)
    }

    #[test]
    fn the_avatar_draws_in_third_person_at_the_player_and_hides_in_first_person() {
        let (mut app, _, avatar) = app_with_avatar();
        let views = |app: &App| app.world().get::<EntityViews>(avatar).copied();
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
        assert_eq!(
            app.world().get::<DrawnAt>(avatar),
            Some(&DrawnAt(PhysicsTransform {
                translation: DVec3::new(10.0, 64.0, -3.0),
                rotation: Rotation::new(90.0, 15.0),
            }))
        );
        let living = app.world().get::<Living>(avatar).unwrap();
        assert_eq!((living.previous_head_yaw, living.head_yaw), (0.0, 90.0));
    }

    #[test]
    fn the_avatar_walks_with_the_player_and_its_yaw_lags_behind_the_head() {
        let (mut app, player, avatar) = app_with_avatar();
        let walk_speed = |app: &App| {
            app.world()
                .get::<Living>(avatar)
                .unwrap()
                .walk
                .speed
                .current
        };
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(walk_speed(&app), 0.0);
        let mut from = DVec3::new(10.0, 64.0, -3.0);
        for _ in 0..4 {
            app.world_mut().despawn(player);
            let next = spawn_player(&mut app, from, 90.0, 15.0);
            from += DVec3::X * 0.2;
            app.world_mut()
                .get_mut::<PhysicsTransform>(next)
                .unwrap()
                .translation = from;
            app.world_mut().run_schedule(FixedUpdate);
        }
        let living = app.world().get::<Living>(avatar).unwrap();
        assert!(living.walk.speed.current > 0.0);
        assert!(living.walk.position > 0.0);
        assert!((living.body_yaw - 90.0).abs() <= 50.0);
        assert_eq!(living.head_yaw, 90.0);
        assert_ne!(living.body_yaw, living.head_yaw);
    }

    #[test]
    fn the_avatar_draws_by_the_mode_the_sleep_the_invisibility_and_the_game_mode() {
        use CameraMode::{FirstPerson, ThirdPersonBack};
        let cases = [
            (
                ThirdPersonBack,
                true,
                Pose::Standing,
                GameMode::Survival,
                false,
            ),
            (
                ThirdPersonBack,
                true,
                Pose::Standing,
                GameMode::Spectator,
                true,
            ),
            (
                ThirdPersonBack,
                false,
                Pose::Standing,
                GameMode::Survival,
                true,
            ),
            (
                FirstPerson,
                false,
                Pose::Standing,
                GameMode::Survival,
                false,
            ),
            (FirstPerson, false, Pose::Sleeping, GameMode::Survival, true),
            (FirstPerson, true, Pose::Sleeping, GameMode::Survival, false),
        ];
        for (mode, invisible, pose, game_mode, drawn) in cases {
            let (mut app, player, avatar) = app_with_avatar();
            *app.world_mut().resource_mut::<CameraMode>() = mode;
            app.world_mut()
                .entity_mut(player)
                .insert(PlayerGameMode(game_mode));
            app.world_mut()
                .entity_mut(player)
                .insert(Invisible(invisible));
            app.world_mut()
                .get_mut::<LocalMotion>(player)
                .unwrap()
                .0
                .pose = pose;
            app.update();
            let expected = if drawn {
                EntityViews::WORLD
            } else {
                EntityViews(0)
            };
            assert_eq!(
                app.world().get::<EntityViews>(avatar),
                Some(&expected),
                "{mode:?} {invisible} {pose:?} {game_mode:?}"
            );
        }
    }

    #[test]
    fn the_slot_systems_read_the_pose_and_the_health_of_the_player_in_the_same_frame() {
        #[derive(Resource, Default)]
        struct Drawn(Option<(Pose, ShownHealth)>);

        let mut app = App::new();
        app.init_resource::<Time<Fixed>>()
            .init_resource::<CameraMode>()
            .init_resource::<Drawn>()
            .add_plugins(LocalPlayerAvatarPlugin)
            .add_systems(
                PostUpdate,
                (|avatar: Single<(&Pose, &ShownHealth), With<LocalPlayerAvatar>>,
                  mut drawn: ResMut<Drawn>| {
                    let (&pose, &health) = avatar.into_inner();
                    drawn.0 = Some((pose, health));
                })
                .in_set(EntitySlotSystems),
            );
        let player = spawn_player(&mut app, DVec3::ZERO, 0.0, 0.0);
        app.world_mut().spawn((
            host_living_entity(
                EntityType::Player,
                Uuid::default(),
                PhysicsTransform::default(),
            )
            .unwrap(),
            LocalPlayerAvatar,
            EntityViews(0),
        ));
        for (pose, health) in [(Pose::Swimming, 7.0), (Pose::Crouching, 0.0)] {
            app.world_mut()
                .get_mut::<LocalMotion>(player)
                .unwrap()
                .0
                .pose = pose;
            give_health(&mut app, player, health);
            app.update();
            assert_eq!(
                app.world().resource::<Drawn>().0,
                Some((pose, ShownHealth(health)))
            );
        }
    }

    #[test]
    fn a_dying_player_on_a_vehicle_ticks_only_when_the_vehicle_ticks() {
        for (loaded, expected) in [
            (true, (TickRun::Ticks, 3, 3)),
            (false, (TickRun::Stopped, 0, 0)),
        ] {
            let (mut app, player, avatar) = app_with_avatar();
            let mut columns = ColumnStore::default();
            columns.enter(ColumnLayout::new(-4, 8).unwrap());
            if loaded {
                columns.insert(ColumnPos::new(0, 0), Column::unlit(-4, Vec::new()));
            }
            app.insert_resource(columns);
            let vehicle = spawn_pig(&mut app);
            app.world_mut().entity_mut(player).insert(Riding(vehicle));
            give_health(&mut app, player, 0.0);
            app.update();
            for _ in 0..3 {
                app.world_mut().run_schedule(FixedUpdate);
            }
            let avatar = app.world().entity(avatar);
            assert_eq!(
                (
                    *avatar.get::<TickRun>().unwrap(),
                    avatar.get::<Age>().unwrap().get(),
                    avatar.get::<Living>().unwrap().death_time,
                ),
                expected,
                "loaded: {loaded}"
            );
        }
    }

    #[test]
    fn an_entity_that_rides_the_player_ticks_until_the_death_of_the_player_ends() {
        let (mut app, player, avatar) = app_with_avatar();
        let rider = spawn_pig(&mut app);
        app.world_mut().entity_mut(rider).insert(Riding(player));
        let clock = |app: &App| {
            let rider = app.world().entity(rider);
            (
                *rider.get::<TickRun>().unwrap(),
                rider.get::<Age>().unwrap().get(),
            )
        };
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(clock(&app), (TickRun::Ticks, 1));
        app.world_mut()
            .get_mut::<Living>(avatar)
            .unwrap()
            .death_time = u32::from(CORPSE_REMOVAL_TICKS);
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(clock(&app), (TickRun::Stopped, 1));
    }

    struct PlayedLife {
        session: TestSession,
        avatar: Entity,
    }

    impl PlayedLife {
        const PLACE: DVec3 = DVec3::new(8.5, 200.0, 2.5);

        fn new() -> Self {
            let mut session = TestSession::new(
                (
                    ClientPlayerPlugin,
                    LocalPlayerPlugin,
                    ClientWorldPlugin,
                    ClientEntityPlugin,
                    CameraPlugin,
                    LocalPlayerAvatarPlugin,
                ),
                (),
            );
            session
                .app
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<Time<Fixed>>()
                .insert_resource(CameraMode::ThirdPersonBack);
            stone_floor(&mut session.app, ColumnLayout::new(0, 2).unwrap());
            session
                .app
                .world_mut()
                .entity_mut(session.connection)
                .insert(ServerProfile {
                    id: Uuid::default(),
                    username: "player".to_owned(),
                });
            session.receive(login(GameMode::Survival).unwrap()).unwrap();
            let world = session.app.world_mut();
            session.player = world
                .query_filtered::<Entity, With<LocalPlayer>>()
                .single(world)
                .unwrap();
            let avatar = world
                .query_filtered::<Entity, With<LocalPlayerAvatar>>()
                .single(world)
                .unwrap();
            let mut life = Self { session, avatar };
            life.start();
            life
        }

        fn start(&mut self) {
            self.set_health(20.0);
            self.session
                .receive(ClientboundPlayerPosition {
                    teleport_id: VarInt(1),
                    position: Self::PLACE,
                    velocity: DVec3::ZERO,
                    look: Look::default(),
                    flags: RelativeFlags::default(),
                })
                .unwrap();
            self.session.insert(PlayerLoad::Loaded);
        }

        fn set_health(&mut self, health: f32) {
            self.session
                .receive(ClientboundSetHealth {
                    health,
                    food: VarInt(20),
                    saturation: 5.0,
                })
                .unwrap();
            self.session.app.update();
        }

        fn respawn(&mut self) {
            self.session
                .receive(ClientboundRespawn {
                    player_spawn_info: spawn_info(GameMode::Survival).unwrap(),
                    data_to_keep: KeptPlayerData::default(),
                })
                .unwrap();
            self.start();
        }

        fn tick(&mut self) {
            self.session.app.world_mut().run_schedule(FixedUpdate);
            self.session.app.update();
        }

        fn living(&self) -> &Living {
            self.session.app.world().get(self.avatar).unwrap()
        }

        fn image(&mut self) -> (EntityViews, DVec3, Vec3) {
            let world = self.session.app.world_mut();
            let camera = world
                .query_filtered::<&Transform, With<PlayerCamera>>()
                .single(world)
                .unwrap()
                .translation;
            (
                *world.get::<EntityViews>(self.avatar).unwrap(),
                self.session.position().unwrap(),
                camera,
            )
        }
    }

    #[test]
    fn a_respawn_starts_the_new_life_without_the_death_and_the_hurt_of_the_old_one() {
        let mut life = PlayedLife::new();
        life.set_health(0.0);
        life.session
            .receive(ClientboundDamageEvent {
                entity_id: VarInt(OWN_PLAYER),
                damage_type: VarInt(0),
                cause_entity_id: VarInt(0),
                direct_entity_id: VarInt(0),
                source_position: None,
            })
            .unwrap();
        for _ in 0..5 {
            life.tick();
        }
        assert_eq!((life.living().hurt_time, life.living().death_time), (5, 5));
        life.respawn();
        life.tick();
        assert_eq!((life.living().hurt_time, life.living().death_time), (0, 0));
    }

    #[test]
    fn the_death_ends_after_twenty_ticks_and_a_respawn_draws_the_player_again() {
        let mut life = PlayedLife::new();
        life.tick();
        life.set_health(0.0);
        let mut last = life.image();
        for _ in 0..19 {
            life.tick();
            let image = life.image();
            assert_eq!(image.0, EntityViews::WORLD);
            assert!(image.1.y < last.1.y, "the dying player falls");
            last = image;
        }
        assert_eq!(life.living().death_time, 19);
        life.tick();
        let ended = life.image();
        assert_eq!((ended.0, life.living().death_time), (EntityViews(0), 20));
        for _ in 0..3 {
            life.tick();
            assert_eq!(life.image(), ended);
        }

        life.respawn();
        life.tick();
        let (views, position, camera) = life.image();
        assert_eq!((views, life.living().death_time), (EntityViews::WORLD, 0));
        assert!(position.y > ended.1.y, "the player is at the new place");
        for _ in 0..2 {
            life.tick();
        }
        assert_ne!(life.image().2, camera, "the camera moves again");
    }

    #[test]
    fn dying_for_twenty_ticks_brings_the_projection_to_the_death_zoom() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .add_plugins((
                CameraPlugin,
                EntityTickPlugin::<ColumnStore>::default(),
                LocalPlayerAvatarPlugin,
            ))
            .insert_resource(FovOptions {
                fov: 70,
                effect_scale: 1.0,
            });
        let player = spawn_player(&mut app, DVec3::new(0.0, 64.0, 0.0), 0.0, 0.0);
        app.world_mut().spawn((
            host_living_entity(
                EntityType::Player,
                Uuid::default(),
                PhysicsTransform::default(),
            )
            .unwrap(),
            LocalPlayerAvatar,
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

        give_health(&mut app, player, 0.0);
        app.update();
        for _ in 0..20 {
            app.world_mut().run_schedule(FixedUpdate);
            app.update();
        }
        let dying = field_of_view_degrees(&mut app);
        assert!((dying - 65.0).abs() < 0.01, "{dying}");
    }
}
