use glam::DVec3;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundEntityPositionSync, PositionPath,
};
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_registry_fixtures::test_corpus;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

use crate::passengers::set_passengers;
use crate::simulated_step::{client_over_a_floor, set_entry, set_type_entry, stack};
use crate::{Client, add_entity};

const SWIMMER: i32 = 1;
const BOAT: i32 = 2;
const SLIME_SIZE: u8 = 18;
const CELL: BlockPos = BlockPos::new(8, 4, 8);
const CENTRE: DVec3 = DVec3::new(8.5, 4.0, 8.5);

fn fluid(name: &str, level: &str) -> BlockStateId {
    let block = test_corpus().0.block(name).expect("the corpus has it");
    block
        .with_text(block.default_state_id, "level", level)
        .expect("a fluid has a level")
}

fn over(cells: &[(BlockPos, BlockStateId)]) -> Client {
    let mut client = client_over_a_floor();
    let mut store = client.app.world_mut().resource_mut::<ColumnStore>();
    for &(at, state) in cells {
        store.set_block(at, state);
    }
    client
}

fn in_water(client: &mut Client) -> bool {
    client.inputs(SWIMMER, |inputs| inputs.frame(1.0).in_water)
}

#[test]
fn an_entity_is_in_the_water_that_its_box_touches() {
    let source = fluid("minecraft:water", "0");
    let flowing = fluid("minecraft:water", "7");
    let lava = fluid("minecraft:lava", "0");
    let edge = BlockPos::new(15, 4, 8);
    let above = BlockPos::new(8, 5, 8);
    let pig = EntityType::Pig;
    let player = EntityType::Player;
    for (name, kind, pose, cell, state, position, expected) in [
        ("in water", pig, None, CELL, source, CENTRE, true),
        (
            "above the surface",
            pig,
            None,
            CELL,
            source,
            CENTRE.with_y(4.9),
            false,
        ),
        (
            "the edge of the box in flowing water",
            pig,
            None,
            CELL,
            flowing,
            CENTRE.with_x(7.6),
            true,
        ),
        (
            "the box beside flowing water",
            pig,
            None,
            CELL,
            flowing,
            CENTRE.with_x(7.5),
            false,
        ),
        (
            "above flowing water",
            pig,
            None,
            CELL,
            flowing,
            CENTRE.with_y(4.2),
            false,
        ),
        ("in lava", pig, None, CELL, lava, CENTRE, false),
        (
            "standing under water",
            player,
            None,
            above,
            source,
            CENTRE,
            true,
        ),
        (
            "crawling under water",
            player,
            Some(Pose::Swimming),
            above,
            source,
            CENTRE,
            false,
        ),
        (
            "beside a column that is not loaded",
            pig,
            None,
            edge,
            source,
            CENTRE.with_x(15.2),
            false,
        ),
        (
            "an item that falls into water",
            EntityType::Item,
            None,
            CELL,
            source,
            CENTRE.with_y(4.9),
            true,
        ),
    ] {
        let mut client = over(&[(cell, state)]);
        client.receive(add_entity(SWIMMER, kind, position, 0.0, 0.0));
        if kind == EntityType::Item {
            set_type_entry(&mut client, SWIMMER, MetaDataValue::Slot(stack(1)));
        }
        if let Some(pose) = pose {
            let entity = client.entity(SWIMMER).expect("the entity was added");
            client.app.world_mut().entity_mut(entity).insert(pose);
        }
        client.tick();
        assert_eq!(in_water(&mut client), expected, "{name}");
    }
}

#[test]
fn the_box_in_the_water_has_the_size_of_the_type_and_of_the_entity_data() {
    for (name, kind, size, x, expected) in [
        ("an arrow in water", EntityType::Arrow, None, 9.2, true),
        ("an arrow beside water", EntityType::Arrow, None, 9.3, false),
        ("a boat in water", EntityType::OakBoat, None, 9.6, true),
        ("a boat beside water", EntityType::OakBoat, None, 9.7, false),
        (
            "a slime before its size",
            EntityType::Slime,
            None,
            9.9,
            false,
        ),
        (
            "a slime of the size 4",
            EntityType::Slime,
            Some(4),
            9.9,
            true,
        ),
        (
            "a slime of the size 1",
            EntityType::Slime,
            Some(1),
            9.9,
            false,
        ),
    ] {
        let mut client = over(&[(CELL, fluid("minecraft:water", "0"))]);
        client.receive(add_entity(SWIMMER, kind, CENTRE.with_x(x), 0.0, 0.0));
        if let Some(size) = size {
            let size = MetaDataValue::VarInt(VarInt(size));
            set_entry(&mut client, SWIMMER, SLIME_SIZE, size);
        }
        client.tick();
        assert_eq!(in_water(&mut client), expected, "{name}");
    }
}

fn move_to(end: DVec3) -> ClientboundEntityPositionSync {
    ClientboundEntityPositionSync {
        entity_id: VarInt(SWIMMER),
        position: PositionPath::Linear(end),
        look: Look::default(),
        head_yaw: 0.0,
        on_ground: false,
    }
}

fn flags(client: &mut Client, ticks: usize) -> Vec<bool> {
    let step = |_| {
        client.tick();
        in_water(client)
    };
    (0..ticks).map(step).collect()
}

#[test]
fn an_interpolated_entity_leaves_the_water_in_the_tick_of_its_step() {
    let mut client = over(&[(CELL, fluid("minecraft:water", "0"))]);
    client.receive(add_entity(SWIMMER, EntityType::Pig, CENTRE, 0.0, 0.0));
    assert_eq!(flags(&mut client, 1), [true]);
    client.receive(move_to(CENTRE.with_y(6.0)));
    assert_eq!(flags(&mut client, 3), [true, false, false]);
}

#[test]
fn a_type_with_no_fluid_test_is_never_in_water() {
    let sand = test_corpus().0.default_state("minecraft:sand");
    let sand = sand.expect("the corpus has it");
    for (kind, expected) in [
        (EntityType::FallingBlock, false),
        (EntityType::EndCrystal, false),
        (EntityType::ItemFrame, false),
        (EntityType::Interaction, false),
        (EntityType::Marker, false),
        (EntityType::Tnt, true),
        (EntityType::Minecart, true),
        (EntityType::OakBoat, true),
    ] {
        let mut client = over(&[(CELL, fluid("minecraft:water", "0"))]);
        let mut packet = add_entity(SWIMMER, kind, CENTRE, 0.0, 0.0);
        packet.data = VarInt(i32::from(sand.number()));
        client.receive(packet);
        assert_eq!(flags(&mut client, 2), [expected; 2], "{kind:?}");
    }
}

#[test]
fn a_simulated_entity_is_in_water_at_its_position_of_the_test() {
    for (name, kind, y, expected) in [
        ("TNT after its fall", EntityType::Tnt, 4.9, [true; 3]),
        (
            "an orb before its fall",
            EntityType::ExperienceOrb,
            4.9,
            [false, false, true],
        ),
        (
            "an orb after its first tick",
            EntityType::ExperienceOrb,
            4.0,
            [false, true, true],
        ),
    ] {
        let mut client = over(&[(CELL, fluid("minecraft:water", "0"))]);
        client.receive(add_entity(SWIMMER, kind, CENTRE.with_y(y), 0.0, 0.0));
        assert_eq!(flags(&mut client, 3), expected, "{name}");
    }
}

#[test]
fn an_entity_keeps_its_flag_while_it_does_not_tick() {
    for (kind, expected) in [(EntityType::Pig, true), (EntityType::Player, false)] {
        let mut client = over(&[(CELL, fluid("minecraft:water", "0"))]);
        client.receive(add_entity(SWIMMER, kind, CENTRE, 0.0, 0.0));
        assert_eq!(flags(&mut client, 1), [true], "{kind:?}");
        let mut store = client.app.world_mut().resource_mut::<ColumnStore>();
        store.remove(ColumnPos::new(0, 0));
        assert_eq!(flags(&mut client, 2), [expected; 2], "{kind:?}");
    }
}

#[test]
fn a_boat_keeps_its_passenger_dry_until_it_is_under_water() {
    let source = fluid("minecraft:water", "0");
    let above = BlockPos::new(8, 5, 8);
    for (name, cells, vehicle, expected) in [
        (
            "a boat that floats",
            &[(CELL, source)][..],
            EntityType::OakBoat,
            false,
        ),
        (
            "a boat under water",
            &[(CELL, source), (above, source)],
            EntityType::OakBoat,
            true,
        ),
        ("a minecart", &[(CELL, source)], EntityType::Minecart, true),
    ] {
        let mut client = over(cells);
        let position = CENTRE.with_y(4.5);
        client.receive(add_entity(BOAT, vehicle, position, 0.0, 0.0));
        client.receive(add_entity(SWIMMER, EntityType::Pig, position, 0.0, 0.0));
        client.receive(set_passengers(BOAT, &[SWIMMER]));
        client.tick();
        client.tick();
        assert_eq!(in_water(&mut client), expected, "{name}");
    }
}
