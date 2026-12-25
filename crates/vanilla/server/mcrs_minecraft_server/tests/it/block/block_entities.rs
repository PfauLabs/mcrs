use std::borrow::Cow;

use crate::block::block_break::{breaker_at, default_state, part_state, server};
use crate::support::{Out, saved_block_entities, ticks, write_block};
use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_anvil::{PaletteLookup, Properties, parse_chunk};
use mcrs_minecraft_block_entity::{BeeOccupant, EndGatewayData, GeneratedBlockEntity};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_bus::{ColumnAudience, PacketPayload};
use mcrs_minecraft_engine_column_lifecycle::{ColumnLoading, SectionSimulation, TicketPlugin};
use mcrs_minecraft_engine_column_streams::packet_entry;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_section::{
    BlockEntity, InSection, SectionBlockEntities, SectionIndex, SectionStage, SectionStageChanged,
    spawn_block_entities,
};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_nbt::Nbt;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::{Decode, Encode};
use mcrs_minecraft_protocol_clientbound::chunk::{ChunkData, ChunkDataBlockEntity};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_voxel::{BlockStateId, SectionPos};

fn section_pos() -> SectionPos {
    SectionPos::new(2, 4, -1)
}

fn generated_nest() -> GeneratedBlockEntity {
    GeneratedBlockEntity::Beehive {
        x: 35,
        y: 71,
        z: -14,
        bees: vec![BeeOccupant::bee(128), BeeOccupant::bee(401)],
    }
}

fn every_kind() -> Vec<(GeneratedBlockEntity, u16)> {
    vec![
        (generated_nest(), 33),
        (
            GeneratedBlockEntity::chest(
                mcrs_voxel::BlockPos::new(33, 64, -3),
                "minecraft:chests/simple_dungeon".to_owned(),
                -8_123_456_789,
            ),
            1,
        ),
        (
            GeneratedBlockEntity::mob_spawner(
                mcrs_voxel::BlockPos::new(46, 79, -16),
                "minecraft:skeleton",
            ),
            9,
        ),
        (
            GeneratedBlockEntity::EndGateway(EndGatewayData {
                x: 40,
                y: 70,
                z: -9,
                age: 0,
                exit_portal: Some([100, 50, -100]),
                exact_teleport: true,
            }),
            22,
        ),
    ]
}

struct NoPalette;

impl<V> PaletteLookup<V> for NoPalette {
    fn resolve(&mut self, _name: &str, _properties: Properties<'_>) -> Option<V> {
        None
    }
}

fn try_saved_column(
    block_entities: Vec<NbtCompound>,
) -> Result<mcrs_minecraft_anvil::Chunk, mcrs_minecraft_anvil::ChunkError> {
    let mut root = NbtCompound::new();
    root.put_int("DataVersion", VERSION.world_version);
    root.put_int("xPos", 2);
    root.put_int("zPos", -1);
    root.put_int("yPos", -4);
    root.put_string("status", "minecraft:full".to_string());
    root.put_list(
        "block_entities",
        block_entities
            .into_iter()
            .map(NbtTag::Compound)
            .collect::<Vec<_>>(),
    );
    let bytes = Nbt::new(String::new(), root).write().unwrap();
    parse_chunk(&bytes, &mut NoPalette, &mut NoPalette, |_| true)
}

fn saved_column(block_entities: Vec<NbtCompound>) -> mcrs_minecraft_anvil::Chunk {
    try_saved_column(block_entities).expect("the saved column parses")
}

fn positioned(id: &str) -> NbtCompound {
    let mut compound = NbtCompound::new();
    compound.put_string("id", id.to_string());
    compound.put_int("x", 35);
    compound.put_int("y", 71);
    compound.put_int("z", -14);
    compound
}

fn read_back_through_anvil(entries: &[GeneratedBlockEntity]) -> Vec<GeneratedBlockEntity> {
    let compounds = entries
        .iter()
        .map(|entry| {
            mcrs_minecraft_nbt_serde::to_nbt_compound(entry).expect("the entry serialises")
        })
        .collect();
    saved_block_entities(&saved_column(compounds))
        .expect("every entry names a kind this build reads")
}

#[test]
fn an_unknown_kind_is_dropped_and_a_broken_known_kind_is_an_error() {
    let jukebox = positioned("minecraft:jukebox");
    let read = saved_block_entities(&saved_column(vec![jukebox])).expect("a jukebox is skipped");
    assert!(read.is_empty());

    let mut broken = positioned("minecraft:beehive");
    broken.put_string("bees", "not a list".to_string());
    assert!(saved_block_entities(&saved_column(vec![broken])).is_err());

    let mut no_coordinates = NbtCompound::new();
    no_coordinates.put_string("id", "minecraft:beehive".to_string());
    assert!(try_saved_column(vec![no_coordinates]).is_err());

    for entry in every_kind().iter().map(|(entry, _)| entry) {
        let compound = mcrs_minecraft_nbt_serde::to_nbt_compound(entry).expect("serialises");
        let id = compound.get_string("id").expect("tagged by its id");
        assert!(
            GeneratedBlockEntity::kind_of(id).is_some(),
            "{id} is not a generated kind"
        );
    }
}

fn wire_form(world: &World, entity: Entity) -> GeneratedBlockEntity {
    world.get::<BlockEntity>(entity).expect("a kind").0.clone()
}

fn app_with_section(section_pos: SectionPos) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins(TicketPlugin);
    let dim = app
        .world_mut()
        .spawn((
            SectionIndex::default(),
            ColumnLoading::bounded(section_pos.y..=section_pos.y),
            SectionSimulation::default(),
        ))
        .id();
    let section = app
        .world_mut()
        .spawn((
            section_pos,
            InDimension(dim),
            SectionBlockEntities::default(),
        ))
        .id();
    app.world_mut()
        .get_mut::<SectionIndex>(dim)
        .unwrap()
        .insert(section_pos, section);
    (app, dim, section)
}

#[test]
fn every_generated_kind_survives_a_save_load_round_trip_and_reaches_a_client() {
    let kinds = every_kind();
    let generated: Vec<GeneratedBlockEntity> =
        kinds.iter().map(|(entry, _)| entry.clone()).collect();

    let loaded = read_back_through_anvil(&generated);
    assert_eq!(
        loaded, generated,
        "the save form the generator wrote is what the anvil reader hands back"
    );

    let (mut app, _, section) = app_with_section(section_pos());
    let mut commands = app.world_mut().commands();
    spawn_block_entities(commands.reborrow(), section, loaded);
    app.world_mut().flush();

    let held = app
        .world()
        .get::<SectionBlockEntities>(section)
        .expect("the section keeps its index")
        .to_vec();
    assert_eq!(
        held.len(),
        kinds.len(),
        "one entity per kind, under the section they sit in"
    );

    let mut entries: Vec<ChunkDataBlockEntity<'static>> = Vec::new();
    for entity in &held {
        assert_eq!(
            app.world().get::<InSection>(*entity).map(|link| link.0),
            Some(section),
            "and it links back to that section"
        );
        entries.push(
            packet_entry(
                &wire_form(app.world(), *entity),
                BlockStateId::AIR,
                mcrs_minecraft_registry_fixtures::blocks(),
            )
            .expect("the wire entry encodes"),
        );
    }

    let mut bytes = Vec::new();
    ChunkData {
        heightmaps: Vec::new(),
        data: &[],
        block_entities: Cow::Owned(entries),
    }
    .encode(&mut bytes)
    .expect("the chunk packet encodes");
    let decoded = ChunkData::decode(&mut bytes.as_slice()).expect("and decodes");

    assert_eq!(decoded.block_entities.len(), kinds.len());
    for entry in decoded.block_entities.iter() {
        let ChunkDataBlockEntity {
            packed_xz,
            y,
            kind,
            data,
        } = entry;
        let (expected, expected_kind) = kinds
            .iter()
            .find(|(candidate, _)| {
                let pos = candidate.position();
                *packed_xz == (((pos.x & 15) << 4) | (pos.z & 15)) as i8 && i32::from(*y) == pos.y
            })
            .expect("an entry the client did not receive");
        for saved_only in ["id", "x", "y", "z", "SpawnPotentials"] {
            assert!(
                data.get(saved_only).is_none(),
                "{saved_only} stays on the server"
            );
        }
        assert_eq!(
            data.get("Delay").is_some(),
            matches!(expected, GeneratedBlockEntity::MobSpawner { .. }),
            "a spawner sends its timers and nothing else sends them"
        );
        assert_eq!(
            kind.id().number(),
            *expected_kind,
            "named by its registry index"
        );
        let pos = expected.position();
        assert_eq!(*packed_xz, (((pos.x & 15) << 4) | (pos.z & 15)) as i8);
        assert_eq!(i32::from(*y), pos.y);
    }
}

#[test]
fn despawning_a_section_leaves_no_orphan_block_entity() {
    let (mut app, dim, section) = app_with_section(section_pos());
    let entries: Vec<GeneratedBlockEntity> =
        every_kind().into_iter().map(|(entry, _)| entry).collect();
    let count = entries.len();
    let mut commands = app.world_mut().commands();
    spawn_block_entities(commands.reborrow(), section, entries);
    app.world_mut().flush();

    let held = app
        .world()
        .get::<SectionBlockEntities>(section)
        .unwrap()
        .to_vec();
    assert_eq!(held.len(), count);

    app.world_mut()
        .entity_mut(section)
        .insert(SectionStage::Unloading);
    app.world_mut().write_message(SectionStageChanged {
        section,
        pos: section_pos(),
        dim,
        from: Some(SectionStage::Loaded),
        to: SectionStage::Unloading,
    });
    app.world_mut().run_schedule(FixedUpdate);

    assert!(
        app.world().get_entity(section).is_err(),
        "the section is gone"
    );
    for entity in held {
        assert!(
            app.world().get_entity(entity).is_err(),
            "and a custom link cascades nothing, so the despawn had to take it through the index"
        );
    }
}

#[test]
fn a_saved_occupant_names_the_entity_it_holds() {
    let compound =
        mcrs_minecraft_nbt_serde::to_nbt_compound(&generated_nest()).expect("the hive writes");
    let NbtTag::List(bees) = compound.get("bees").expect("the hive carries its bees") else {
        panic!("bees is a list");
    };
    assert_eq!(bees.len(), 2);
    for bee in bees {
        let NbtTag::Compound(bee) = bee else {
            panic!("an occupant is a compound")
        };
        let NbtTag::Compound(entity_data) = bee.get("entity_data").expect("entity_data is written")
        else {
            panic!("entity_data is a compound")
        };
        assert_eq!(
            entity_data.get("id"),
            Some(&NbtTag::String("minecraft:bee".to_owned()))
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Sent {
    Block(u16),
    Data(NbtCompound),
}

#[test]
fn sim_set_005_the_data_of_a_block_entity_follows_the_change_of_its_block() {
    const SPAWNER: &str = "minecraft:trial_spawner";
    const CHEST: &str = "minecraft:chest";
    let pos = generated_nest().position();
    let mut server = server();
    let mut spawner = |state| part_state(&mut server, SPAWNER, &[("trial_spawner_state", state)]);
    let [waiting, active] = ["waiting_for_players", "active"].map(&mut spawner);
    let chest = default_state(&mut server, CHEST);
    let turned = part_state(&mut server, CHEST, &[("facing", "south")]);
    let stone = default_state(&mut server, "minecraft:stone");
    let breaker = breaker_at(&mut server, GameMode::Creative, BlockStateId::AIR, pos);

    let mut spawns = NbtCompound::new();
    spawns.put_long("next_mob_spawns_at", 0);
    let everyone = ColumnAudience::Everyone;
    let newcomers = ColumnAudience::Newcomers;
    let clients = BlockUpdateFlags::CLIENTS;
    let silent = BlockUpdateFlags::empty();
    let cases = [
        (
            SPAWNER,
            waiting,
            active,
            clients,
            everyone,
            Some(spawns.clone()),
        ),
        (
            SPAWNER,
            active,
            waiting,
            clients,
            everyone,
            Some(NbtCompound::new()),
        ),
        (SPAWNER, waiting, active, silent, newcomers, Some(spawns)),
        (SPAWNER, active, stone, clients, everyone, None),
        (CHEST, chest, turned, clients, everyone, None),
    ];
    for (id, from, to, flags, audience, data) in cases {
        write_block(&mut server, breaker.dimension, pos, from, clients);
        ticks(&mut server, 2);

        write_block(&mut server, breaker.dimension, pos, to, flags);
        let sent: Vec<(ColumnAudience, Sent)> = ticks(&mut server, 2)
            .into_iter()
            .filter_map(|out| match out {
                Out::Change(change) => Some((change.audience, change.payload)),
                _ => None,
            })
            .filter_map(|(audience, payload)| match payload {
                PacketPayload::BlockUpdate(update) if update.block_pos == pos => {
                    Some((audience, Sent::Block(update.block_state_id.0)))
                }
                PacketPayload::BlockEntityData(update) if update.pos == pos => {
                    Some((audience, Sent::Data(update.data?.1)))
                }
                _ => None,
            })
            .collect();
        let expected: Vec<(ColumnAudience, Sent)> = [Sent::Block(to.number())]
            .into_iter()
            .chain(data.map(Sent::Data))
            .map(|sent| (audience, sent))
            .collect();
        assert_eq!(sent, expected, "{id} {from:?} -> {to:?} {flags:?}");
        write_block(
            &mut server,
            breaker.dimension,
            pos,
            BlockStateId::AIR,
            clients,
        );
        ticks(&mut server, 2);
    }
}

#[test]
fn sim_set_002_a_block_entity_comes_and_goes_with_its_block() {
    const CHEST: &str = "minecraft:chest";
    const STONE: &str = "minecraft:stone";
    let pos = generated_nest().position();
    let mut server = server();
    let breaker = breaker_at(&mut server, GameMode::Creative, BlockStateId::AIR, pos);
    let cases: [(&[&str], Option<BlockEntityType>); 7] = [
        (&[STONE], None),
        (&[CHEST], Some(BlockEntityType::Chest)),
        (&["minecraft:copper_chest"], Some(BlockEntityType::Chest)),
        (&["minecraft:bee_nest"], Some(BlockEntityType::Beehive)),
        (&[CHEST, STONE], None),
        (&[STONE, CHEST, STONE, CHEST], Some(BlockEntityType::Chest)),
        (&["minecraft:air"], None),
    ];
    for (blocks, expected) in cases {
        for block in blocks {
            let state = default_state(&mut server, block);
            let clients = BlockUpdateFlags::CLIENTS;
            write_block(&mut server, breaker.dimension, pos, state, clients);
        }
        ticks(&mut server, 2);
        let world = server.world();
        let kinds: Vec<BlockEntityType> = world
            .query::<&BlockEntity>()
            .iter(world)
            .map(|BlockEntity(entry)| entry.kind())
            .collect();
        assert_eq!(kinds, Vec::from_iter(expected), "{blocks:?}");
    }
}
