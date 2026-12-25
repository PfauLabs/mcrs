use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{PlayerGameMode, PreviousGameMode};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundRespawn;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;

use crate::hardcore_mode::HardcoreMode;
use crate::health_packets::{NEW_PLAYER_FOOD, NEW_PLAYER_HEALTH};
use crate::player_at::player_at;
use crate::player_load::{LoadProgress, PlayerLoad};
use crate::respawn_screen::RespawnScreen;
use mcrs_minecraft_client_session::{
    InSession, JoinSettings, LocalPlayer, LocalPlayerSpawned, PlayerSpawn,
};
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_inventory_file::PlayerItems;
use mcrs_minecraft_player_holders::restore_holders;

pub(crate) fn add_observers(app: &mut App) {
    app.world_mut().register_system_cached(restore_holders);
    app.add_observer(on_joined).add_observer(on_respawn);
}

fn game_modes(spawn: &PlayerSpawnInfo) -> (PlayerGameMode, PreviousGameMode) {
    (
        PlayerGameMode(spawn.game_mode),
        PreviousGameMode(spawn.prev_game_mode.0),
    )
}

fn on_joined(
    event: On<Insert<JoinSettings>>,
    settings: Query<&JoinSettings>,
    players: Query<Entity, With<LocalPlayer>>,
    mut commands: Commands,
) {
    let Ok(settings) = settings.get(event.entity) else {
        return;
    };
    let respawn_screen = RespawnScreen::from_settings(settings);
    let hardcore_mode = HardcoreMode::from_settings(settings);
    let player = if let Ok(player) = players.single() {
        commands
            .entity(player)
            .insert((respawn_screen, hardcore_mode));
        player
    } else if players.is_empty() {
        let mut player = commands.spawn((
            player_at(DVec3::ZERO, 0.0, 0.0),
            respawn_screen,
            hardcore_mode,
            NEW_PLAYER_FOOD,
            InSession(event.entity),
            PlayerLoad::Loading(LoadProgress::default()),
        ));
        spawn_health(player.reborrow(), InitialHealth::new(NEW_PLAYER_HEALTH));
        if let Some(bases) = mcrs_minecraft_entity::attribute_bases(EntityType::Player) {
            spawn_attributes(player.reborrow(), AttributeInstances::new(bases));
        }
        let player = player.id();
        commands.run_system_cached_with(restore_holders, (player, PlayerItems::default()));
        player
    } else {
        return;
    };
    commands.entity(player).insert(game_modes(&settings.spawn));
    commands.trigger(LocalPlayerSpawned {
        entity: player,
        spawn: PlayerSpawn::Login,
    });
}

fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    players: Query<Entity, With<LocalPlayer>>,
    mut commands: Commands,
) {
    let Some(respawn) = event.packet() else {
        return;
    };
    if let Ok(player) = players.single() {
        commands
            .entity(player)
            .insert(game_modes(&respawn.player_spawn_info));
        commands.trigger(LocalPlayerSpawned {
            entity: player,
            spawn: PlayerSpawn::Respawn(respawn.data_to_keep),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::{LocalMotion, health_packets, local_motion};
    use mcrs_minecraft_block::definition::Blocks;
    use mcrs_minecraft_client_session::{EntityDataPlugin, JoinedGame};
    use mcrs_minecraft_engine_damage::HealthRequest;
    use mcrs_minecraft_entity_visual::SyncedData;
    use mcrs_minecraft_protocol::Packet;
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
    use mcrs_minecraft_registries::CurrentRegistries;

    use mcrs_minecraft_block::definition::build_block_definitions;
    use mcrs_minecraft_datapack::ReadError;
    use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
    use mcrs_minecraft_dimension_key::registry_keys::DIMENSION_TYPE;
    use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
    use mcrs_minecraft_entity_data_key::registry_keys::CAT_VARIANT;
    use mcrs_minecraft_entity_data_key::registry_keys::CatVariant;
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_particle::{BlockParticle, ParticleOptions};
    use mcrs_minecraft_pose::Pose;
    use mcrs_minecraft_protocol::ConnectionState;
    use mcrs_minecraft_protocol::{Encode, VarInt};
    use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
    use mcrs_minecraft_protocol_field::entity_data_index::{AIR_SUPPLY, POSE};
    use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
    use mcrs_minecraft_registries::{Declaration, RegistriesBuilder};
    use mcrs_minecraft_registry_receive::{Received, receive};
    use mcrs_minecraft_resource::ResourceLocationBuf;
    use mcrs_minecraft_resource_id::Id;
    use mcrs_minecraft_wire::BlockStateNumber;

    fn name(text: &str) -> ResourceLocationBuf {
        ResourceLocationBuf::read(text).unwrap()
    }

    fn session(cats: usize) -> CurrentRegistries {
        let types = [
            "minecraft:overworld",
            "minecraft:the_nether",
            "minecraft:the_end",
            "minecraft:beta",
        ]
        .map(name)
        .to_vec();
        let cats = (0..cats)
            .map(|n| name(&format!("minecraft:cat{n}")))
            .collect();
        let declarations = vec![
            Declaration::fixed(DIMENSION_TYPE.location().into(), types),
            Declaration::fixed(CAT_VARIANT.location().into(), cats),
        ];
        let (registries, _) = receive(
            RegistriesBuilder::new(declarations).unwrap(),
            &Received::default(),
            None::<fn(&str) -> Result<Vec<u8>, ReadError>>,
        )
        .unwrap();
        CurrentRegistries::new(registries)
    }

    fn settings() -> JoinSettings {
        JoinSettings {
            hardcore: false,
            show_death_screen: true,
            spawn: PlayerSpawnInfo::new(
                Id::<DimensionType>::checked(0, 8).unwrap(),
                OVERWORLD.into(),
                GameMode::Survival,
            ),
        }
    }

    struct Client {
        app: App,
        connection: Entity,
    }

    impl Client {
        fn playing(registries: Option<CurrentRegistries>) -> Self {
            let mut app = App::new();
            add_observers(&mut app);
            app.add_plugins(EntityDataPlugin)
                .add_message::<HealthRequest>()
                .add_observer(health_packets::on_set_entity_data)
                .add_observer(local_motion::on_set_entity_data);
            let (definitions, _) = build_block_definitions::<&str>(&[], Vec::new()).unwrap();
            app.insert_resource(Blocks(Arc::new(definitions)));
            if let Some(registries) = registries {
                app.insert_resource(registries);
            }
            let connection = app.world_mut().spawn(ConnectionState::Game).id();
            Client { app, connection }
        }

        fn deliver<P: Packet + Encode>(&mut self, packet: &P) {
            mcrs_minecraft_client_session_fixtures::receive(&mut self.app, self.connection, packet)
                .unwrap();
        }

        fn dropped(&self) -> bool {
            self.app.world().get_entity(self.connection).is_err()
        }
    }

    #[test]
    fn the_player_that_the_first_login_spawns_waits_for_the_level() {
        let mut client = Client::playing(Some(session(0)));
        client
            .app
            .world_mut()
            .entity_mut(client.connection)
            .insert(settings());

        let mut players = client
            .app
            .world_mut()
            .query_filtered::<&PlayerLoad, With<LocalPlayer>>();
        assert_eq!(
            players.single(client.app.world()).ok(),
            Some(&PlayerLoad::Loading(LoadProgress::default())),
            "the client reports the player loaded only once the level around it is there"
        );
    }

    #[test]
    fn a_cat_variant_outside_the_session_registry_drops_the_connection() {
        let entity_data = |variant: u16| ClientboundSetEntityData {
            entity_id: VarInt(5),
            metadata: Metadata(vec![MetadataEntry {
                index: 20,
                value: MetaDataValue::CatVariant(Id::<CatVariant>::checked(variant, 3).unwrap()),
            }]),
        };

        let mut client = Client::playing(Some(session(2)));

        client.deliver(&entity_data(1));
        assert!(!client.dropped(), "the last cat variant of the session");

        client.deliver(&entity_data(2));
        assert!(client.dropped(), "one past the session's cat variants");
    }

    #[test]
    fn a_block_state_outside_the_definitions_drops_the_connection() {
        let state = BlockStateNumber(u16::MAX);
        for value in [
            MetaDataValue::BlockState(state),
            MetaDataValue::Particles(vec![ParticleOptions::Block(BlockParticle {
                block_state: state,
            })]),
        ] {
            let mut client = Client::playing(Some(session(0)));
            client.deliver(&ClientboundSetEntityData {
                entity_id: VarInt(5),
                metadata: Metadata(vec![MetadataEntry {
                    index: 8,
                    value: value.clone(),
                }]),
            });
            assert!(client.dropped(), "{value:?}");
        }
    }

    #[test]
    fn one_refused_entry_keeps_every_entry_of_the_packet_from_the_player() {
        let mut client = Client::playing(Some(session(0)));
        let world = client.app.world_mut();
        world.entity_mut(client.connection).insert(JoinedGame {
            player_id: 5,
            dimensions: Vec::new(),
        });
        let player = world
            .spawn((
                LocalPlayer,
                health_packets::HealthPackets::default(),
                LocalMotion::spawned(GameMode::Survival, DVec3::ZERO),
                SyncedData::default(),
            ))
            .id();

        client.deliver(&ClientboundSetEntityData {
            entity_id: VarInt(5),
            metadata: Metadata(vec![
                MetadataEntry {
                    index: AIR_SUPPLY,
                    value: MetaDataValue::VarInt(VarInt(7)),
                },
                MetadataEntry {
                    index: POSE,
                    value: MetaDataValue::Pose(Pose::Swimming),
                },
                MetadataEntry {
                    index: 8,
                    value: MetaDataValue::BlockState(BlockStateNumber(u16::MAX)),
                },
            ]),
        });

        assert!(client.dropped());
        let world = client.app.world();
        assert_eq!(
            world.get::<SyncedData>(player),
            Some(&SyncedData::default())
        );
        assert!(world.resource::<Messages<HealthRequest>>().is_empty());
    }
}
