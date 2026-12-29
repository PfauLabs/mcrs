use bevy::prelude::*;
use mcrs_minecraft_client_player::{
    LocalMotion, LocalPlayerAvatar, LocalPlayerTick, PreviousPosition,
};
use mcrs_minecraft_client_session::{InSession, LocalPlayer, LocalPlayerSpawned};
use mcrs_minecraft_engine_entity::{Riding, Transform as PhysicsTransform};
use mcrs_minecraft_engine_entity_visual::{CameraEntity, CameraMode, HostTick, host_living_entity};
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{Invisible, ShownHealth};
use mcrs_minecraft_entity_view::{EntitySlotSystems, EntityViews, FramePosed};
use mcrs_minecraft_entity_visual::{
    ClientEntityTick, Living, Motion, PacketPath, Placement, Rotation, TickRun,
};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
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
        host_living_entity(EntityType::Player, profile.id, Placement::default())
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
    avatar: Single<(&mut Living, &mut HostTick), With<LocalPlayerAvatar>>,
) {
    let (mut living, mut tick) = avatar.into_inner();
    living.hurt_time = 0;
    living.death_time = 0;
    tick.set_if_neq(HostTick::Alone);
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
    player: Single<(&PhysicsTransform, &PreviousPosition, Option<&Riding>), With<LocalPlayer>>,
    avatar: Single<
        (&mut Motion, &mut Living, &mut HostTick, &mut TickRun),
        (With<LocalPlayerAvatar>, Without<LocalPlayer>),
    >,
) {
    let (transform, previous, riding) = player.into_inner();
    let (mut motion, mut living, mut tick, mut run) = avatar.into_inner();
    if living.death_ended() {
        tick.set_if_neq(HostTick::Held);
        run.set_if_neq(TickRun::Stopped);
        return;
    }
    tick.set_if_neq(riding.map_or(HostTick::Alone, |riding| HostTick::After(riding.0)));
    let yaw = transform.rotation.yaw();
    let pitch = transform.rotation.pitch();
    motion.snap(Placement::new(**previous, yaw, pitch));
    motion.start(
        Some(PacketPath::Linear(transform.translation)),
        Some(Rotation { yaw, pitch }),
        1,
    );
    if living.head_yaw != yaw {
        living.head_yaw = yaw;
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
            &mut Motion,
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
    let (avatar, mut motion, &pose, &shown, run, living, mut views) = avatar.into_inner();
    let yaw = transform.rotation.yaw();
    let placement = Placement::new(
        previous.lerp(
            transform.translation,
            run.partial_tick(time.overstep_fraction_f64()),
        ),
        yaw,
        transform.rotation.pitch(),
    );
    if motion.current != placement {
        motion.current = placement;
    }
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
    use mcrs_minecraft_client_player::player_at;
    use mcrs_minecraft_client_session::PlayerSpawn;
    use mcrs_minecraft_engine_entity_visual::EntityTickPlugin;
    use mcrs_minecraft_engine_health::{InitialHealth, spawn_health};
    use mcrs_minecraft_entity_visual::ClientEntity;
    use mcrs_minecraft_motion_state::Age;
    use mcrs_minecraft_player_motion_state::PlayerState;
    use mcrs_minecraft_protocol::uuid::Uuid;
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
                host_living_entity(EntityType::Player, Uuid::default(), Placement::default())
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
        let motion = app.world().get::<Motion>(avatar).unwrap();
        assert_eq!(motion.current.position, DVec3::new(10.0, 64.0, -3.0));
        assert_eq!(motion.current.yaw, 90.0);
        assert_eq!(motion.current.pitch, 15.0);
        assert_eq!(app.world().get::<Living>(avatar).unwrap().head_yaw, 90.0);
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
            host_living_entity(EntityType::Player, Uuid::default(), Placement::default()).unwrap(),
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
            let vehicle = app
                .world_mut()
                .spawn((
                    ClientEntity {
                        network_id: 1,
                        uuid: Uuid::default(),
                    },
                    EntityType::Pig,
                    Motion::new(Placement::default(), DVec3::ZERO),
                    Age::new(0),
                ))
                .id();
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
    fn a_respawn_starts_the_new_life_without_the_death_and_the_hurt_of_the_old_one() {
        let (mut app, player, avatar) = app_with_avatar();
        app.add_observer(on_local_player_spawned);
        give_health(&mut app, player, 0.0);
        app.update();
        app.world_mut().get_mut::<Living>(avatar).unwrap().hurt();
        for _ in 0..5 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let times = |app: &App| {
            let living = app.world().get::<Living>(avatar).unwrap();
            (living.hurt_time, living.death_time)
        };
        assert_eq!(times(&app), (5, 5));
        give_health(&mut app, player, 20.0);
        app.world_mut().trigger(LocalPlayerSpawned {
            entity: player,
            spawn: PlayerSpawn::Login,
        });
        app.update();
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(times(&app), (0, 0));
    }

    #[test]
    fn the_death_ends_after_twenty_ticks_and_a_respawn_draws_the_player_again() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Fixed>>()
            .add_plugins((
                CameraPlugin,
                EntityTickPlugin::<ColumnStore>::default(),
                LocalPlayerAvatarPlugin,
            ));
        app.insert_resource(CameraMode::ThirdPersonBack);
        let player = spawn_player(&mut app, DVec3::new(0.0, 64.0, 0.0), 0.0, 0.0);
        let avatar = app
            .world_mut()
            .spawn((
                host_living_entity(EntityType::Player, Uuid::default(), Placement::default())
                    .unwrap(),
                LocalPlayerAvatar,
                EntityViews(0),
            ))
            .id();
        let fall = |app: &mut App| {
            let mut player = app.world_mut().entity_mut(player);
            let mut transform = player.get_mut::<PhysicsTransform>().unwrap();
            transform.translation.y -= 1.0;
            let position = transform.translation;
            player.insert(PreviousPosition::new(position));
            app.world_mut().run_schedule(FixedUpdate);
            app.update();
        };
        let state = |app: &mut App| {
            let mut cameras = app
                .world_mut()
                .query_filtered::<&Transform, With<PlayerCamera>>();
            let camera = cameras.single(app.world()).unwrap().translation;
            let avatar = app.world().entity(avatar);
            (
                *avatar.get::<EntityViews>().unwrap(),
                avatar.get::<Living>().unwrap().death_time,
                camera,
            )
        };
        give_health(&mut app, player, 0.0);
        app.update();
        for _ in 0..19 {
            fall(&mut app);
        }
        let (views, death_time, camera) = state(&mut app);
        assert_eq!((views, death_time), (EntityViews::WORLD, 19));
        for _ in 0..3 {
            fall(&mut app);
            assert_eq!(state(&mut app), (EntityViews(0), 20, camera));
        }

        give_health(&mut app, player, 20.0);
        app.world_mut().trigger(LocalPlayerSpawned {
            entity: player,
            spawn: PlayerSpawn::Login,
        });
        app.update();
        fall(&mut app);
        let (views, death_time, respawned) = state(&mut app);
        assert_eq!((views, death_time), (EntityViews::WORLD, 0));
        assert_ne!(respawned, camera);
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
            host_living_entity(EntityType::Player, Uuid::default(), Placement::default()).unwrap(),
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
