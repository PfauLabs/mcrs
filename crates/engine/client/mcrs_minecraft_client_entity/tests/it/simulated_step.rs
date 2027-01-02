use std::sync::LazyLock;

use glam::DVec3;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_client_column::Column;
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_client_entity::NetworkEntities;
use mcrs_minecraft_client_session::ClientPhysicsTables;
use mcrs_minecraft_client_session_fixtures::air_section;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::collision_table;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::TickRun;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundEntityPositionSync, ClientboundSetEntityData, ClientboundTickingState,
    ClientboundTickingStep, PositionPath,
};
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_item_table, test_registries};
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

use crate::{Client, add_entity};

const ITEM: i32 = 1;
const FALLING_BLOCK: i32 = 2;
const TYPE_ENTRY: u8 = 8;
const NO_GRAVITY_ENTRY: u8 = 5;
const FLOOR: BlockPos = BlockPos::new(8, 0, 8);
const SPAWN_Y: f64 = 10.0;
const MIN_Y: f64 = -64.0;

fn state(name: &str) -> BlockStateId {
    test_corpus()
        .0
        .default_state(name)
        .expect("the corpus has the block")
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let tags = test_registries()
        .tags::<Block>()
        .expect("the test registries declare block tags");
    Tables::new(collision_table(&test_corpus().0, &tags))
});

pub(crate) fn client_over_a_floor() -> Client {
    let mut store = ColumnStore::default();
    store.enter(ColumnLayout::new(-4, 8).expect("a column extent"));
    store.insert(
        ColumnPos::new(0, 0),
        Column::unlit(-4, vec![air_section(0); 8]),
    );
    store.set_block(FLOOR, state("minecraft:stone"));
    let arrived = store
        .get(ColumnPos::new(0, 0))
        .expect("the column is in the store")
        .clone();
    let blocks = test_corpus().0.clone();
    let registries = CurrentRegistries::new(test_registries().clone());
    let tables = ClientPhysicsTables::new(TABLES.clone());
    let mut client = Client::new();
    client.app.insert_resource(store);
    client.app.insert_resource(blocks);
    client.app.insert_resource(registries);
    client.app.insert_resource(test_item_table());
    client.app.insert_resource(tables);
    client
        .app
        .world_mut()
        .write_message(ColumnChange::Arrived(ColumnPos::new(0, 0), arrived));
    client
}

pub(crate) fn stack(count: u8) -> WireStack {
    WireStack::decode(&mut &[count, 1, 0, 0][..]).expect("the stack decodes")
}

pub(crate) fn set_type_entry(client: &mut Client, id: i32, value: MetaDataValue<'static>) {
    set_entry(client, id, TYPE_ENTRY, value);
}

pub(crate) fn set_entry(client: &mut Client, id: i32, index: u8, value: MetaDataValue<'static>) {
    client.receive(ClientboundSetEntityData {
        entity_id: VarInt(id),
        metadata: Metadata(vec![MetadataEntry { index, value }]),
    });
}

fn add(client: &mut Client, id: i32, kind: EntityType, y: f64, data: i32) {
    let mut packet = add_entity(id, kind, DVec3::new(8.5, y, 8.5), 0.0, 0.0);
    packet.data = VarInt(data);
    client.receive(packet);
}

fn add_at(client: &mut Client, id: i32, kind: EntityType, position: DVec3, velocity: DVec3) {
    let mut packet = add_entity(id, kind, position, 0.0, 0.0);
    packet.movement = LpVec3(velocity);
    client.receive(packet);
}

fn ticks(client: &mut Client, count: u32) {
    for _ in 0..count {
        client.tick();
    }
}

fn item_resting_on_the_floor() -> Client {
    let mut client = client_over_a_floor();
    add(&mut client, ITEM, EntityType::Item, SPAWN_Y, 0);
    set_type_entry(&mut client, ITEM, MetaDataValue::Slot(stack(1)));
    ticks(&mut client, 100);
    client
}

fn an_item_and_a_falling_block_fall_between_updates_and_rest_on_the_floor() {
    const GRAVITY: f64 = 0.04;
    let drag = f64::from(0.98_f32);
    let sand = i32::from(state("minecraft:sand").number());
    let mut client = client_over_a_floor();
    add(&mut client, ITEM, EntityType::Item, SPAWN_Y, 0);
    set_type_entry(&mut client, ITEM, MetaDataValue::Slot(stack(1)));
    add(
        &mut client,
        FALLING_BLOCK,
        EntityType::FallingBlock,
        SPAWN_Y,
        sand,
    );

    let v1 = -GRAVITY;
    let v2 = v1 * drag - GRAVITY;
    let v3 = v2 * drag - GRAVITY;
    let expected = [SPAWN_Y + v1, SPAWN_Y + v1 + v2, SPAWN_Y + v1 + v2 + v3];
    for (tick, y) in expected.into_iter().enumerate() {
        client.tick();
        for id in [ITEM, FALLING_BLOCK] {
            let body = client.motion(id);
            assert!(
                (body.position.y - y).abs() < 1e-12,
                "{id}: tick {}: y {} is not {y}",
                tick + 1,
                body.position.y
            );
            assert!(
                (body.velocity.y - [v1, v2, v3][tick] * drag).abs() < 1e-12,
                "{id}: tick {}: the velocity after the drag",
                tick + 1
            );
        }
    }

    ticks(&mut client, 100);
    for id in [ITEM, FALLING_BLOCK] {
        let body = client.motion(id);
        assert_eq!(
            body.position,
            DVec3::new(8.5, 1.0, 8.5),
            "{id} rests on the floor"
        );
        assert!(body.flags.on_ground, "{id} is on the ground");
    }
}

#[test]
fn the_client_steps_a_simulated_entity_as_its_type_and_the_world_say() {
    an_item_and_a_falling_block_fall_between_updates_and_rest_on_the_floor();
    the_client_removes_a_spent_entity_in_the_tick_that_its_type_ends_it();
    an_item_without_gravity_stays_in_the_air_until_the_server_gives_it_back();
    a_resting_item_falls_when_the_block_under_it_goes_away();
    an_orb_target_moves_with_the_step_of_the_orb();
    an_item_in_a_column_that_is_not_loaded_does_not_tick();
    an_item_moves_into_a_column_that_is_not_loaded_as_into_air();
    an_entity_steps_once_for_each_visual_tick_and_not_in_a_run_in_which_the_world_does_not_tick();
}

struct Removal {
    name: &'static str,
    kind: EntityType,
    y: f64,
    data: i32,
    entry: Option<MetaDataValue<'static>>,
    kept_for: u32,
}

fn the_client_removes_a_spent_entity_in_the_tick_that_its_type_ends_it() {
    let below_world = MIN_Y - 64.0 + 0.1;
    let cases = [
        Removal {
            name: "a later fuse replaces the count, then the TNT burns out",
            kind: EntityType::Tnt,
            y: SPAWN_Y,
            data: 0,
            entry: Some(MetaDataValue::VarInt(VarInt(2))),
            kept_for: 1,
        },
        Removal {
            name: "an item with an empty stack",
            kind: EntityType::Item,
            y: SPAWN_Y,
            data: 0,
            entry: Some(MetaDataValue::Slot(stack(0))),
            kept_for: 0,
        },
        Removal {
            name: "an item that starts its third step below the world",
            kind: EntityType::Item,
            y: below_world,
            data: 0,
            entry: Some(MetaDataValue::Slot(stack(1))),
            kept_for: 2,
        },
        Removal {
            name: "a falling block of air",
            kind: EntityType::FallingBlock,
            y: SPAWN_Y,
            data: 0,
            entry: None,
            kept_for: 0,
        },
        Removal {
            name: "a falling block whose data names no block state",
            kind: EntityType::FallingBlock,
            y: SPAWN_Y,
            data: i32::MAX,
            entry: None,
            kept_for: 0,
        },
        Removal {
            name: "an orb skips its first step, then starts its fourth step below the world",
            kind: EntityType::ExperienceOrb,
            y: below_world,
            data: 0,
            entry: None,
            kept_for: 4,
        },
    ];
    for case in cases {
        let name = case.name;
        let mut client = client_over_a_floor();
        add(&mut client, ITEM, case.kind, case.y, case.data);
        if let Some(entry) = case.entry {
            set_type_entry(&mut client, ITEM, entry);
        }
        ticks(&mut client, case.kept_for);
        let entity = client.entity(ITEM);
        assert!(
            entity.is_some_and(|entity| client.app.world().get_entity(entity).is_ok()),
            "{name}: kept for {} ticks",
            case.kept_for
        );
        client.tick();
        assert_eq!(client.entity(ITEM), None, "{name}: no network id");
        assert!(
            entity.is_some_and(|entity| client.app.world().get_entity(entity).is_err()),
            "{name}: removed"
        );
        assert_eq!(
            *client.app.world().resource::<NetworkEntities>(),
            NetworkEntities::default()
        );
    }
}

fn an_item_without_gravity_stays_in_the_air_until_the_server_gives_it_back() {
    let mut client = client_over_a_floor();
    add(&mut client, ITEM, EntityType::Item, SPAWN_Y, 0);
    set_type_entry(&mut client, ITEM, MetaDataValue::Slot(stack(1)));
    set_entry(
        &mut client,
        ITEM,
        NO_GRAVITY_ENTRY,
        MetaDataValue::Boolean(true),
    );
    let start = client.motion(ITEM).position;
    ticks(&mut client, 10);
    assert_eq!(client.motion(ITEM).position, start);

    set_entry(
        &mut client,
        ITEM,
        NO_GRAVITY_ENTRY,
        MetaDataValue::Boolean(false),
    );
    ticks(&mut client, 10);
    let fallen = client.motion(ITEM).position;
    assert!(fallen.y < start.y - 0.1, "the item falls: {fallen}");
}

fn a_resting_item_falls_when_the_block_under_it_goes_away() {
    let mut client = item_resting_on_the_floor();
    assert_eq!(client.motion(ITEM).position.y, 1.0);

    let world = client.app.world_mut();
    world
        .resource_mut::<ColumnStore>()
        .set_block(FLOOR, BlockStateId::AIR);
    world.write_message(ColumnChange::Reblocked(FLOOR, BlockStateId::AIR));
    ticks(&mut client, 4);

    let body = client.motion(ITEM);
    assert!(
        body.position.y < 1.0,
        "the item falls: y {}",
        body.position.y
    );
    assert!(!body.flags.on_ground);
}

fn an_orb_target_moves_with_the_step_of_the_orb() {
    const ORB: i32 = 3;
    const CONTROL: i32 = 4;
    let mut client = client_over_a_floor();
    add_at(
        &mut client,
        ORB,
        EntityType::ExperienceOrb,
        DVec3::new(12.5, SPAWN_Y, 12.5),
        DVec3::ZERO,
    );
    add_at(
        &mut client,
        CONTROL,
        EntityType::ExperienceOrb,
        DVec3::new(4.5, SPAWN_Y, 4.5),
        DVec3::ZERO,
    );
    ticks(&mut client, 4);
    let control_at_update = client.motion(CONTROL).position;
    let target = client.motion(ORB).position + DVec3::new(0.0, 0.5, 1.0);
    client.receive(ClientboundEntityPositionSync {
        entity_id: VarInt(ORB),
        position: PositionPath::Linear(target),
        look: Look::default(),
        head_yaw: 0.0,
        on_ground: false,
    });
    ticks(&mut client, 3);
    let fallen = client.motion(CONTROL).position - control_at_update;
    assert!(fallen.y < -0.1, "the orbs fall: {fallen}");
    let orb = client.motion(ORB).position;
    assert!(
        orb.distance(target + fallen) < 1e-9,
        "the orb reaches the target moved by its own fall: {orb} != {}",
        target + fallen
    );
}

fn an_item_in_a_column_that_is_not_loaded_does_not_tick() {
    let velocity = DVec3::new(0.0, 0.2, 0.1);
    let mut client = client_over_a_floor();
    add_at(
        &mut client,
        ITEM,
        EntityType::Item,
        DVec3::new(24.5, SPAWN_Y, 8.5),
        velocity,
    );
    set_type_entry(&mut client, ITEM, MetaDataValue::Slot(stack(1)));
    let before = client.motion(ITEM);
    ticks(&mut client, 5);
    let after = client.motion(ITEM);
    assert_eq!(
        (after.position, after.velocity),
        (before.position, before.velocity)
    );
    let entity = client.entity(ITEM).expect("the item was added");
    assert_eq!(
        client.app.world().get::<Age>(entity).map(|age| age.get()),
        Some(0)
    );
}

#[test]
fn only_a_player_ticks_and_interpolates_in_a_column_that_is_not_loaded() {
    let start = DVec3::new(24.5, SPAWN_Y, 8.5);
    let end = start + 3.0 * DVec3::X;
    for (kind, age, snaps, run) in [
        (EntityType::Player, 1, false, TickRun::Ticks),
        (EntityType::Pig, 0, true, TickRun::Stopped),
    ] {
        let mut client = client_over_a_floor();
        client.receive(add_entity(1, kind, start, 0.0, 0.0));
        client.receive(ClientboundEntityPositionSync {
            entity_id: VarInt(1),
            position: PositionPath::Linear(end),
            look: Look::default(),
            head_yaw: 0.0,
            on_ground: false,
        });
        client.tick();
        let (seen_age, position) =
            client.inputs(1, |inputs| (inputs.age.get(), inputs.transform.translation));
        assert_eq!(
            (seen_age, position.x >= end.x, client.tick_run(1)),
            (age, snaps, run),
            "{kind:?}"
        );
    }
}

fn an_item_moves_into_a_column_that_is_not_loaded_as_into_air() {
    const CONTROL: i32 = 3;
    let velocity = DVec3::new(0.25, 0.1, 0.0);
    let mut client = client_over_a_floor();
    for (id, x) in [(ITEM, 15.9), (CONTROL, 4.9)] {
        add_at(
            &mut client,
            id,
            EntityType::Item,
            DVec3::new(x, SPAWN_Y, 8.5),
            velocity,
        );
        set_type_entry(&mut client, id, MetaDataValue::Slot(stack(1)));
    }
    let start = [ITEM, CONTROL].map(|id| client.motion(id).position);
    client.tick();
    let [edge, control] = [ITEM, CONTROL].map(|id| client.motion(id).position);
    assert!(
        edge.x > 16.0,
        "the item enters the column that is not loaded: {edge}"
    );
    let [edge_start, control_start] = start;
    assert!(
        ((edge - edge_start) - (control - control_start)).length() < 1e-9,
        "the item moves as the item in the air: {edge} {control}"
    );
}

fn an_entity_steps_once_for_each_visual_tick_and_not_in_a_run_in_which_the_world_does_not_tick() {
    let mut client = client_over_a_floor();
    add(&mut client, ITEM, EntityType::Item, SPAWN_Y, 0);
    set_type_entry(&mut client, ITEM, MetaDataValue::Slot(stack(1)));
    client.receive(ClientboundTickingState {
        tick_rate: 20.0,
        frozen: true,
    });
    let mut seen = vec![client.motion(ITEM)];
    client.tick();
    seen.push(client.motion(ITEM));
    client.receive(ClientboundTickingStep { steps: VarInt(1) });
    client.tick();
    seen.push(client.motion(ITEM));
    client.tick();
    seen.push(client.motion(ITEM));
    let moved: Vec<bool> = seen
        .windows(2)
        .map(|pair| pair[0].velocity != pair[1].velocity)
        .collect();
    assert_eq!(moved, [false, true, false]);
    let entity = client.entity(ITEM).expect("the item was added");
    assert_eq!(
        client.app.world().get::<Age>(entity).map(|age| age.get()),
        Some(1)
    );
}
