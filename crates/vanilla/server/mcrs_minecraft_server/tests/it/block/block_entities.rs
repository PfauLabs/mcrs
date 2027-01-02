use std::borrow::Cow;

use crate::block::block_break::{breaker_at, default_state, part_state, server};
use crate::support::{Out, saved_block_entities, ticks, write_block};
use crate::world::world_server::place_block_entity;
use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::Entity;
use bevy_ecs::world::World;
use mcrs_minecraft_anvil::{PaletteLookup, Properties, parse_chunk_in_slot};
use mcrs_minecraft_block_entity::{
    BeeOccupant, EndGatewayData, SavedBlockEntity, TypedBlockEntity,
};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_bus::{ColumnAudience, PacketPayload};
use mcrs_minecraft_engine_column_lifecycle::{ColumnLoading, SectionSimulation, TicketPlugin};
use mcrs_minecraft_engine_column_streams::packet_entry;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_section::{
    BlockEntity, BlockEntityInSection, SectionBlockEntities, SectionIndex, SectionStage,
    SectionStageChanged, spawn_block_entities,
};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_protocol_clientbound::chunk::{ChunkData, ChunkDataBlockEntity};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_wire::{Decode, Encode};
use mcrs_voxel::{BlockStateId, ColumnPos, SectionPos};

fn section_pos() -> SectionPos {
    SectionPos::new(2, 4, -1)
}

fn generated_nest() -> TypedBlockEntity {
    TypedBlockEntity::Beehive {
        x: 35,
        y: 71,
        z: -14,
        bees: vec![BeeOccupant::bee(128), BeeOccupant::bee(401)],
    }
}

fn every_kind() -> Vec<(TypedBlockEntity, u16)> {
    vec![
        (generated_nest(), 33),
        (
            TypedBlockEntity::chest(
                mcrs_voxel::BlockPos::new(33, 64, -3),
                "minecraft:chests/simple_dungeon".to_owned(),
                -8_123_456_789,
            ),
            1,
        ),
        (
            TypedBlockEntity::mob_spawner(
                mcrs_voxel::BlockPos::new(46, 79, -16),
                "minecraft:skeleton",
            ),
            9,
        ),
        (
            TypedBlockEntity::EndGateway(EndGatewayData {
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

fn saved_column(block_entities: Vec<Compound>) -> mcrs_minecraft_anvil::Chunk {
    let mut root = Compound::new();
    root.insert("DataVersion", VERSION.world_version);
    root.insert("xPos", 2);
    root.insert("zPos", -1);
    root.insert("yPos", -4);
    root.insert("status", "minecraft:full".to_string());
    root.insert(
        "block_entities",
        block_entities
            .into_iter()
            .map(Tag::Compound)
            .collect::<Vec<_>>(),
    );
    let mut file = Vec::new();
    root.write_file(&mut file, "").unwrap();
    let bytes = file;
    let slot = ColumnPos::new(2, -1);
    parse_chunk_in_slot(slot, &bytes, &mut NoPalette, &mut NoPalette, |_| true)
        .expect("the saved column parses")
        .expect("the column has a status")
}

fn positioned(id: &str) -> Compound {
    let mut compound = Compound::new();
    compound.insert("id", id.to_string());
    compound.insert("x", 35);
    compound.insert("y", 71);
    compound.insert("z", -14);
    compound
}

fn read_back_through_anvil(entries: &[TypedBlockEntity]) -> Vec<TypedBlockEntity> {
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
fn a_broken_known_kind_is_an_error() {
    let mut broken = positioned("minecraft:beehive");
    broken.insert("bees", "not a list".to_string());
    assert!(saved_block_entities(&saved_column(vec![broken])).is_err());

    let mut no_coordinates = Compound::new();
    no_coordinates.insert("id", "minecraft:beehive".to_string());
    assert_eq!(
        saved_column(vec![no_coordinates.clone()]).block_entities,
        [no_coordinates]
    );

    for entry in every_kind().iter().map(|(entry, _)| entry) {
        let compound = mcrs_minecraft_nbt_serde::to_nbt_compound(entry).expect("serialises");
        let id = compound.get_str("id").expect("tagged by its id");
        assert_eq!(BlockEntityType::read(&id), Some(entry.kind()), "{id}");
    }
}

fn records(entries: Vec<TypedBlockEntity>) -> Vec<SavedBlockEntity> {
    entries
        .into_iter()
        .map(|entry| SavedBlockEntity::from_typed(entry).expect("serialises"))
        .collect()
}

fn wire_form(world: &World, entity: Entity) -> SavedBlockEntity {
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
    let generated: Vec<TypedBlockEntity> = kinds.iter().map(|(entry, _)| entry.clone()).collect();

    let loaded = read_back_through_anvil(&generated);
    assert_eq!(
        loaded, generated,
        "the save form the generator wrote is what the anvil reader hands back"
    );

    let (mut app, _, section) = app_with_section(section_pos());
    let mut commands = app.world_mut().commands();
    spawn_block_entities(commands.reborrow(), section, records(loaded));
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
            app.world()
                .get::<BlockEntityInSection>(*entity)
                .map(|link| link.0),
            Some(section),
            "and it links back to that section"
        );
        entries.push(
            packet_entry(
                &wire_form(app.world(), *entity),
                BlockStateId::AIR,
                &crate::support::standalone_corpus().0,
                None::<&RegistryNames<'static>>,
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
            matches!(expected, TypedBlockEntity::MobSpawner { .. }),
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
fn a_kept_entry_reaches_a_client_as_the_type_of_its_block_without_data() {
    let kept = |id: Option<&str>| {
        let mut saved = positioned("minecraft:chest");
        saved.retain(|key, _| key != "id");
        if let Some(id) = id {
            saved.insert("id", id.to_owned());
        }
        saved.insert("LootTable", "minecraft:chests/simple_dungeon".to_owned());
        let mut stack = Compound::new();
        stack.insert("id", "minecraft:bread".to_owned());
        saved.insert("Items", vec![Tag::Compound(stack)]);
        SavedBlockEntity::Kept(saved)
    };

    let without_data = ChunkDataBlockEntity {
        packed_xz: 0x32,
        y: 71,
        kind: BlockEntityType::Chest,
        data: Cow::Owned(Compound::new()),
    };
    for (id, block, expected) in [
        (
            Some("minecraft:chest"),
            "minecraft:chest",
            Some(without_data.clone()),
        ),
        (None, "minecraft:chest", Some(without_data.clone())),
        (
            Some("minecraft:barrel"),
            "minecraft:chest",
            Some(without_data),
        ),
        (Some("minecraft:chest"), "minecraft:stone", None),
    ] {
        let sent = packet_entry(
            &kept(id),
            mcrs_minecraft_registry_fixtures::block_state(block, &[]),
            &crate::support::standalone_corpus().0,
            None::<&RegistryNames<'static>>,
        );
        assert_eq!(sent, expected, "{id:?} in {block}");
    }
}

#[test]
fn despawning_a_section_leaves_no_orphan_block_entity() {
    let (mut app, dim, section) = app_with_section(section_pos());
    let entries: Vec<TypedBlockEntity> = every_kind().into_iter().map(|(entry, _)| entry).collect();
    let count = entries.len();
    let mut commands = app.world_mut().commands();
    spawn_block_entities(commands.reborrow(), section, records(entries));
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
    let TagRef::List(bees) = compound.get("bees").expect("the hive carries its bees") else {
        panic!("bees is a list");
    };
    assert_eq!(bees.len(), 2);
    for bee in bees.iter() {
        let TagRef::Compound(bee) = bee else {
            panic!("an occupant is a compound")
        };
        let TagRef::Compound(entity_data) = bee.get("entity_data").expect("entity_data is written")
        else {
            panic!("entity_data is a compound")
        };
        assert_eq!(
            entity_data.get("id"),
            Some(Tag::from("minecraft:bee".to_owned()).view())
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Sent {
    Block(u16),
    Data(Compound),
}

#[test]
fn sim_set_005_the_data_of_a_block_entity_follows_the_change_of_its_block() {
    const SPAWNER: &str = "minecraft:trial_spawner";
    const CHEST: &str = "minecraft:chest";
    let pos = generated_nest().position();
    let mut server = server();
    let spawner = |state| part_state(SPAWNER, &[("trial_spawner_state", state)]);
    let [waiting, active] = ["waiting_for_players", "active"].map(spawner);
    let chest = default_state(CHEST);
    let turned = part_state(CHEST, &[("facing", "south")]);
    let stone = default_state("minecraft:stone");
    breaker_at(&mut server, GameMode::Creative, BlockStateId::AIR, pos);

    let mut spawns = Compound::new();
    spawns.insert("next_mob_spawns_at", 0_i64);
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
            Some(Compound::new()),
        ),
        (SPAWNER, waiting, active, silent, newcomers, Some(spawns)),
        (SPAWNER, active, stone, clients, everyone, None),
        (CHEST, chest, turned, clients, everyone, None),
    ];
    for (id, from, to, flags, audience, data) in cases {
        server.at_tick_start(move |world| write_block(world, pos, from, clients));
        ticks(&mut server, 2);
        let saved = saved_block_entities(&saved_column(vec![positioned(id)])).unwrap();
        server.at_tick_start(move |world| {
            for entry in saved {
                place_block_entity(world, entry);
            }
        });
        ticks(&mut server, 2);

        server.at_tick_start(move |world| write_block(world, pos, to, flags));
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
        server.at_tick_start(move |world| write_block(world, pos, BlockStateId::AIR, clients));
        ticks(&mut server, 2);
    }
}
