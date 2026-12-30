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
use mcrs_voxel::{BlockPos, BlockStateId};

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

#[test]
fn an_entity_that_ticks_leaves_the_water_and_a_stopped_entity_keeps_its_flag() {
    for (name, kind, end, expected) in [
        (
            "above the water",
            EntityType::Pig,
            CENTRE.with_y(6.0),
            false,
        ),
        (
            "a player where no column is loaded",
            EntityType::Player,
            CENTRE.with_x(88.5),
            false,
        ),
        (
            "a mob where no column is loaded",
            EntityType::Pig,
            CENTRE.with_x(88.5),
            true,
        ),
    ] {
        let mut client = over(&[(CELL, fluid("minecraft:water", "0"))]);
        client.receive(add_entity(SWIMMER, kind, CENTRE, 0.0, 0.0));
        client.tick();
        assert!(in_water(&mut client), "{name}");
        client.receive(ClientboundEntityPositionSync {
            entity_id: VarInt(SWIMMER),
            position: PositionPath::Linear(end),
            look: Look::default(),
            head_yaw: 0.0,
            on_ground: false,
        });
        for _ in 0..5 {
            client.tick();
        }
        assert_eq!(in_water(&mut client), expected, "{name}");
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
