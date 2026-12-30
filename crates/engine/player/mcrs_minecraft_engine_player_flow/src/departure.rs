use bevy_ecs::message::Message;
use bevy_ecs::world::{EntityRef, EntityWorldMut, World};
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_resource::ResourceKeyBuf;
use tracing::error;

use crate::dimension_change::DimensionChangeError;
use crate::persistence::{self, HandedPlayerWrite, PersistedSnapshotExt, UnreadablePlayerDat};
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_engine_player_swing::PlayerSwing;
use mcrs_minecraft_engine_shared::{
    CaptureCause, GameProfile, HiddenBy, PersistedRegistry, PersistedSnapshot, PlayerFlying,
    PlayerOpLevel,
};
use mcrs_minecraft_engine_tab_list::TabLook;

#[derive(Debug)]
pub struct Departure {
    pub session: PlayerSession,
    pub to: ResourceKeyBuf<DimensionKey>,
    pub arrival: Arrival,
    pub carried: CarriedPlayer,
    pub(crate) write: Option<HandedPlayerWrite>,
}

#[derive(Message, Debug)]
pub enum PlayerTransfer {
    Arrive(Departure),
    Return(Departure),
}

#[derive(Clone, Debug)]
pub struct CarriedPlayer {
    profile: Option<GameProfile>,
    snapshot: PersistedSnapshot,
    swing: Option<PlayerSwing>,
    hidden_by: HiddenBy,
    tab_look: TabLook,
    unreadable: bool,
}

impl CarriedPlayer {
    pub(crate) fn check(player: EntityRef<'_>) -> Result<(), DimensionChangeError> {
        if !(player.contains::<Player>()
            && player.contains::<EntityUuid>()
            && player.contains::<Transform>()
            && player.contains::<PlayerOpLevel>())
        {
            return Err(DimensionChangeError::NoPlayer);
        }
        if !(player.contains::<PlayerGameMode>()
            && player.contains::<PlayerFlying>()
            && player.contains::<TeleportSync>())
        {
            return Err(DimensionChangeError::NoArrivalState);
        }
        Ok(())
    }

    pub(crate) fn take(
        player: &mut EntityWorldMut<'_>,
        cause: CaptureCause,
    ) -> Result<Self, DimensionChangeError> {
        Self::check(player.as_readonly())?;
        let id = player.id();
        let profile = player.get::<GameProfile>().cloned();
        let swing = player.get::<PlayerSwing>().copied();
        let hidden_by = player.get::<HiddenBy>().cloned().unwrap_or_default();
        let tab_look = TabLook::of(player.as_readonly());
        let unreadable = player.contains::<UnreadablePlayerDat>();
        let snapshot = player.world_scope(|world| {
            let Some(registry) = world.get_resource::<PersistedRegistry>() else {
                error!("player transfer has no persisted-component registry");
                return Err(DimensionChangeError::NoArrivalState);
            };
            registry.capture(world, id, cause).map_err(|err| {
                error!(?id, "player transfer state not captured: {err}");
                DimensionChangeError::NoArrivalState
            })
        })?;
        Ok(Self {
            profile,
            snapshot,
            swing,
            hidden_by,
            tab_look,
            unreadable,
        })
    }

    pub fn transform(&self) -> Transform {
        self.snapshot.transform().unwrap_or_default()
    }

    pub(crate) fn uuid(&self) -> EntityUuid {
        EntityUuid(
            self.profile
                .as_ref()
                .map_or(Uuid::nil(), |profile| profile.id),
        )
    }

    pub(crate) fn insert_into(self, world: &mut World, player: bevy_ecs::entity::Entity) {
        let mut snapshot = self.snapshot;
        persistence::forget_placement(&mut snapshot);
        if let Some(profile) = self.profile {
            world.entity_mut(player).insert(profile);
        }
        if self.unreadable {
            world.entity_mut(player).insert(UnreadablePlayerDat);
        }
        if let Some(swing) = self.swing {
            world.entity_mut(player).insert(swing);
        }
        if let Some(registry) = world.remove_resource::<PersistedRegistry>() {
            if let Err(err) = registry.apply(world, player, &snapshot) {
                error!(?player, "player transfer state not applied: {err}");
                world.entity_mut(player).insert(UnreadablePlayerDat);
            }
            world.insert_resource(registry);
        } else {
            error!("player transfer has no persisted-component registry");
        }
        world.flush();
        let mut player = world.entity_mut(player);
        self.hidden_by.restore(&mut player);
        self.tab_look.restore(&mut player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::{PlayerPersistencePlugin, load_player, write_player};
    use crate::player_dimension_change::place;
    use bevy_app::App;
    use bevy_ecs::component::Component;
    use bevy_ecs::entity::Entity;
    use bevy_ecs::lifecycle::Add;
    use bevy_ecs::observer::On;
    use bevy_ecs::prelude::Commands;
    use mcrs_minecraft_engine_bus::GameTime;
    use mcrs_minecraft_engine_dimension::{Dimension, WorldSave};
    use mcrs_minecraft_engine_shared::{Hidden, PersistScope, PersistedAppExt, Unlisted};
    use mcrs_minecraft_player_file_fixtures::{temp_world_dir, test_profile};
    use mcrs_minecraft_protocol::uuid::Uuid;
    use mcrs_minecraft_save::{player_dat_path, read_player_dat};
    use serde::{Deserialize, Serialize};

    #[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct CarriedMarker(u32);

    #[derive(Default)]
    struct Crowd;

    #[derive(Default)]
    struct Vanish;

    fn app_saving_to(dir: &std::path::Path) -> App {
        let mut app = App::new();
        app.add_plugins(PlayerPersistencePlugin);
        app.insert_resource(WorldSave(dir.to_owned()));
        app
    }

    fn player_bundle() -> impl bevy_ecs::bundle::Bundle {
        (
            Player,
            EntityUuid(Uuid::nil()),
            Transform::default(),
            PlayerGameMode::default(),
            PlayerFlying(false),
            PlayerOpLevel(1),
            TeleportSync::default(),
        )
    }

    #[test]
    fn a_registered_player_component_crosses_a_dimension() {
        let mut app = App::new();
        app.add_plugins(PlayerPersistencePlugin);
        app.register_persisted::<CarriedMarker>(&["TestCarried"], PersistScope::TravelOnly)
            .unwrap();
        app.insert_resource(GameTime(42));
        let world = app.world_mut();
        let mut tracker = mcrs_minecraft_swing::SwingTracker::default();
        tracker.try_start(42, 12, mcrs_minecraft_swing::SwingModifiers::default());
        let expected_swing = PlayerSwing(tracker);
        let old = world
            .spawn((
                player_bundle(),
                test_profile(),
                CarriedMarker(9),
                expected_swing,
            ))
            .id();

        let carried = {
            let mut leaving = world.entity_mut(old);
            CarriedPlayer::take(&mut leaving, CaptureCause::DimensionChange).unwrap()
        };
        world.despawn(old);
        let arrived = world
            .spawn((Player, EntityUuid(Uuid::nil()), Transform::default()))
            .id();
        carried.insert_into(world, arrived);

        assert_eq!(world.get::<CarriedMarker>(arrived), Some(&CarriedMarker(9)));
        assert_eq!(
            world.get::<PlayerSwing>(arrived),
            Some(&expected_swing),
            "SWG-STA-005: active swing cooldown survives dimension transfer"
        );
        assert_eq!(
            world.get::<GameProfile>(arrived).map(|profile| profile.id),
            Some(test_profile().id)
        );
    }

    #[test]
    fn a_player_arrives_with_exactly_the_reasons_that_it_carried() {
        fn hide(joined: On<Add<Player>>, mut commands: Commands) {
            commands.entity(joined.entity).insert(Hidden(Crowd));
        }
        fn reasons(world: &World, player: Entity) -> [bool; 5] {
            let hidden_by = world.get::<HiddenBy>(player).unwrap();
            [
                world.entity(player).contains::<Hidden<Crowd>>(),
                world.entity(player).contains::<Hidden<Vanish>>(),
                world.entity(player).contains::<Unlisted<Vanish>>(),
                hidden_by.hides_entity(),
                hidden_by.hides_row(),
            ]
        }
        let mut app = App::new();
        app.add_plugins(PlayerPersistencePlugin);
        app.add_observer(hide);
        let world = app.world_mut();
        world.spawn(Dimension);
        let mut cross = |setup: fn(&mut EntityWorldMut<'_>)| {
            let mut player = world.spawn((player_bundle(), test_profile()));
            setup(&mut player);
            let carried = CarriedPlayer::take(&mut player, CaptureCause::DimensionChange).unwrap();
            player.despawn();
            let arrived = place(world, PlayerSession(1), Transform::default(), carried).unwrap();
            reasons(world, arrived)
        };

        assert_eq!(
            cross(|player| {
                player.remove::<Hidden<Crowd>>();
            }),
            [false; 5],
            "the observer at the arrival does not bring back a removed reason"
        );
        assert_eq!(
            cross(|player| {
                player
                    .remove::<Hidden<Crowd>>()
                    .insert((Hidden(Vanish), Unlisted(Vanish)));
            }),
            [false, true, true, true, true]
        );
    }

    #[test]
    fn an_unreadable_player_file_survives_a_dimension_change_and_a_save() {
        let dir = temp_world_dir().unwrap();
        let path = player_dat_path(&dir, test_profile().id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"not a player file").unwrap();
        let mut app = app_saving_to(&dir);
        let world = app.world_mut();
        let old = world.spawn((player_bundle(), test_profile())).id();
        load_player(world, old);
        assert!(world.get::<UnreadablePlayerDat>(old).is_some());

        let carried =
            CarriedPlayer::take(&mut world.entity_mut(old), CaptureCause::DimensionChange).unwrap();
        world.despawn(old);
        let arrived = world
            .spawn((Player, EntityUuid(Uuid::nil()), Transform::default()))
            .id();
        carried.insert_into(world, arrived);
        write_player(world, arrived, CaptureCause::Autosave);

        assert_eq!(std::fs::read(&path).unwrap(), b"not a player file");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_arrival_apply_keeps_the_player_file_from_being_overwritten() {
        let dir = temp_world_dir().unwrap();
        let path = player_dat_path(&dir, test_profile().id);
        let mut source = app_saving_to(&dir);
        source
            .register_persisted::<CarriedMarker>(&["TestCarried"], PersistScope::TravelOnly)
            .unwrap();
        let world = source.world_mut();
        let old = world
            .spawn((player_bundle(), test_profile(), CarriedMarker(9)))
            .id();
        let carried =
            CarriedPlayer::take(&mut world.entity_mut(old), CaptureCause::DimensionChange).unwrap();

        let mut destination = app_saving_to(&dir);
        let world = destination.world_mut();
        let arrived = world
            .spawn((Player, EntityUuid(Uuid::nil()), Transform::default()))
            .id();
        carried.insert_into(world, arrived);
        assert!(world.get::<UnreadablePlayerDat>(arrived).is_some());
        write_player(world, arrived, CaptureCause::Autosave);

        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_readable_player_file_is_written_after_a_dimension_change() {
        let dir = temp_world_dir().unwrap();
        let mut app = app_saving_to(&dir);
        let world = app.world_mut();
        let old = world.spawn((player_bundle(), test_profile())).id();
        let carried =
            CarriedPlayer::take(&mut world.entity_mut(old), CaptureCause::DimensionChange).unwrap();
        world.despawn(old);
        let arrived = world
            .spawn((Player, EntityUuid(Uuid::nil()), Transform::default()))
            .id();
        carried.insert_into(world, arrived);
        assert!(world.get::<UnreadablePlayerDat>(arrived).is_none());
        write_player(world, arrived, CaptureCause::Autosave);

        assert!(read_player_dat(&dir, test_profile().id).unwrap().is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
