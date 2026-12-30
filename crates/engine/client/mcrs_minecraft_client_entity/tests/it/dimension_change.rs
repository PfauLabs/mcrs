use std::collections::BTreeSet;
use std::thread;
use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use glam::DVec3;
use mcrs_minecraft_chunk::{PalettedContainer, VoxelId};
use mcrs_minecraft_client_column_cache::{ColumnCachePlugin, ColumnStore};
use mcrs_minecraft_client_entity::{ClientEntityPlugin, NetworkEntities};
use mcrs_minecraft_client_session::{ChunkCacheCenter, CurrentDimension};
use mcrs_minecraft_client_session_fixtures::{Joined, joined, login};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::game::ClientboundBundleDelimiter;
use mcrs_minecraft_protocol_clientbound::chunk::{CellKind, SectionDirectBits, encode_section};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLevelChunkWithLight, ClientboundLogin, ClientboundRespawn,
    ClientboundSetChunkCacheCenter,
};
use mcrs_minecraft_protocol_clientbound::{ChunkData, KeptPlayerData, LightData};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{registry_id, test_corpus, test_registries};
use mcrs_minecraft_resource::ResourceKey;
use mcrs_voxel::{ColumnPos, SectionPos};

use crate::add_entity;

#[derive(Clone, Copy, Debug)]
enum Change {
    Login,
    Respawn,
}

fn spawn_info(dimension: ResourceKey<'static, Dimension>) -> PlayerSpawnInfo {
    PlayerSpawnInfo::new(
        registry_id("minecraft:dimension_type", &dimension.to_string()),
        dimension.into(),
        GameMode::Survival,
        63,
    )
}

fn login_to(dimension: ResourceKey<'static, Dimension>) -> ClientboundLogin {
    ClientboundLogin {
        player_spawn_info: spawn_info(dimension),
        ..login(GameMode::Survival).unwrap()
    }
}

fn section_count(dimension: ResourceKey<'static, Dimension>) -> u32 {
    test_registries()
        .registry::<DimensionTypeFile>()
        .unwrap()
        .get(spawn_info(dimension).dimension_type_id)
        .unwrap()
        .height
        >> SectionPos::BITS
}

fn send_world(
    session: &mut Joined,
    center: ColumnPos,
    columns: &[ColumnPos],
    sections: u32,
    entity: i32,
) {
    let mut data = Vec::new();
    for _ in 0..sections {
        encode_section(
            &PalettedContainer::Homogeneous(VoxelId(0)),
            &PalettedContainer::Homogeneous(0),
            SectionDirectBits::of_block_states_and_biomes(1, 1),
            |_| CellKind::Air,
            &mut data,
        )
        .unwrap();
    }
    let server = &mut session.server;
    server
        .send(&ClientboundSetChunkCacheCenter {
            x: VarInt(center.x),
            z: VarInt(center.z),
        })
        .unwrap();
    for &pos in columns {
        server
            .send(&ClientboundLevelChunkWithLight {
                pos,
                chunk_data: ChunkData {
                    data: &data,
                    ..ChunkData::default()
                },
                light_data: LightData::default(),
            })
            .unwrap();
    }
    server
        .send(&add_entity(entity, EntityType::Pig, DVec3::ZERO, 0.0, 0.0))
        .unwrap();
}

#[derive(Debug, PartialEq)]
struct World {
    dimension: Option<String>,
    center: Option<ColumnPos>,
    columns: BTreeSet<ColumnPos>,
    entities: [bool; 2],
}

impl World {
    fn of(session: &Joined) -> Self {
        let world = session.app.world();
        let entities = world.resource::<NetworkEntities>();
        Self {
            dimension: world
                .get::<CurrentDimension>(session.connection)
                .map(|current| current.key.to_string()),
            center: world
                .get::<ChunkCacheCenter>(session.connection)
                .map(|center| center.0),
            columns: world
                .resource::<ColumnStore>()
                .resident()
                .map(|(pos, _)| pos)
                .collect(),
            entities: [1, 2].map(|id| {
                entities
                    .get(id)
                    .is_some_and(|entity| world.get_entity(entity).is_ok())
            }),
        }
    }
}

fn settled(session: &mut Joined, expected: &World) -> World {
    for _ in 0..500 {
        session.app.update();
        if World::of(session) == *expected {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    session.app.update();
    World::of(session)
}

#[test]
fn a_dimension_keeps_what_arrives_in_the_same_read_as_its_change() {
    let (old, new) = (ColumnPos::new(0, 0), ColumnPos::new(40, 0));
    for change in [Change::Login, Change::Respawn] {
        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            ColumnCachePlugin::default(),
            ClientEntityPlugin,
        ))
        .insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource(test_corpus().0.clone());
        let mut session = joined(app).unwrap();

        session.server.send(&login_to(OVERWORLD)).unwrap();
        send_world(&mut session, old, &[old], section_count(OVERWORLD), 1);
        let before = World {
            dimension: Some(OVERWORLD.to_string()),
            center: Some(old),
            columns: BTreeSet::from([old]),
            entities: [true, false],
        };
        assert_eq!(settled(&mut session, &before), before);

        session.server.send(&ClientboundBundleDelimiter).unwrap();
        match change {
            Change::Login => session.server.send(&login_to(THE_NETHER)),
            Change::Respawn => session.server.send(&ClientboundRespawn {
                player_spawn_info: spawn_info(THE_NETHER),
                data_to_keep: KeptPlayerData::new(),
            }),
        }
        .unwrap();
        send_world(&mut session, new, &[new, old], section_count(THE_NETHER), 2);
        session.server.send(&ClientboundBundleDelimiter).unwrap();
        let after = World {
            dimension: Some(THE_NETHER.to_string()),
            center: Some(new),
            columns: BTreeSet::from([new]),
            entities: [false, true],
        };
        assert_eq!(settled(&mut session, &after), after, "{change:?}");
    }
}
