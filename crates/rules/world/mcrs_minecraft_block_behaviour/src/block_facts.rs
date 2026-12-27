use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::Range;

use bitflags::bitflags;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags, FluidState};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::{Direction, DirectionSet};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_voxel_shape::Aabb;
use mcrs_voxel::{BlockStateId, StateTable};

use crate::WorldKinds;

const RAILS: [Block; 4] = [
    Block::Rail,
    Block::PoweredRail,
    Block::DetectorRail,
    Block::ActivatorRail,
];

bitflags! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct FactFlags: u8 {
        const AIR = 1 << 0;
        const RAIL = 1 << 1;
        const REDSTONE_WIRE = 1 << 2;
        const COMPARATOR = 1 << 3;
        const REDSTONE_CONDUCTOR = 1 << 4;
        const ANALOG_OUTPUT = 1 << 5;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateFacts<K: Kinds> {
    pub block: K::Block,
    pub fluid: Option<K::Fluid>,
    pub flags: FactFlags,
    pub wire: DirectionSet,
    pub block_of_fluid: BlockStateId,
    pub collision_boxes: Range<usize>,
}

impl<K: Kinds> StateFacts<K> {
    #[must_use]
    pub fn plain(block: K::Block) -> Self {
        Self {
            block,
            fluid: None,
            flags: FactFlags::empty(),
            wire: DirectionSet::default(),
            block_of_fluid: BlockStateId::AIR,
            collision_boxes: 0..0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlockFacts<K: Kinds> {
    states: StateTable<StateFacts<K>>,
    unknown: StateFacts<K>,
    boxes: Box<[Aabb]>,
    void_air: BlockStateId,
}

impl<K: Kinds> BlockFacts<K> {
    #[must_use]
    pub fn from_rows(
        rows: Vec<StateFacts<K>>,
        boxes: Vec<Aabb>,
        void_air: BlockStateId,
        unknown: K::Block,
    ) -> Option<Self> {
        if rows
            .iter()
            .any(|row| boxes.get(row.collision_boxes.clone()).is_none())
        {
            return None;
        }
        let states = StateTable::from_rows(rows, |row| {
            (
                row.block,
                row.fluid,
                row.flags.bits(),
                Direction::ALL.map(|side| row.wire.contains(side)),
                row.block_of_fluid,
                (row.collision_boxes.start, row.collision_boxes.end),
            )
        })?;
        Some(Self {
            states,
            unknown: StateFacts::plain(unknown),
            boxes: boxes.into_boxed_slice(),
            void_air,
        })
    }

    #[inline]
    #[must_use]
    pub fn of(&self, state: BlockStateId) -> &StateFacts<K> {
        self.states.get(state).unwrap_or(&self.unknown)
    }

    #[inline]
    #[must_use]
    pub fn is(&self, state: BlockStateId, flag: FactFlags) -> bool {
        self.of(state).flags.contains(flag)
    }

    #[must_use]
    pub fn collision_boxes(&self, state: BlockStateId) -> &[Aabb] {
        self.boxes
            .get(self.of(state).collision_boxes.clone())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn void_air(&self) -> BlockStateId {
        self.void_air
    }
}

impl BlockFacts<WorldKinds> {
    #[must_use]
    pub fn bake(definitions: &BlockDefinitions) -> Option<Self> {
        let mut boxes = Vec::new();
        let mut ranges = BTreeMap::new();
        let rows = definitions
            .states()
            .map(|state| {
                let data = definitions.state(state);
                let collision_boxes = ranges
                    .entry(data.collision_shape.0)
                    .or_insert_with(|| {
                        let start = boxes.len();
                        boxes.extend_from_slice(definitions.shape(data.collision_shape));
                        start..boxes.len()
                    })
                    .clone();
                let block = definitions.block_index(state);
                StateFacts {
                    block: block.unwrap_or(Block::Air.id()),
                    fluid: data
                        .fluid
                        .map(|fluid| fluid.fluid)
                        .filter(|fluid| *fluid != Fluid::Empty.id()),
                    flags: flags_of(definitions, state),
                    wire: wire_of(definitions, state),
                    block_of_fluid: block_of_fluid(definitions, state),
                    collision_boxes,
                }
            })
            .collect();
        let void_air = definitions.default_state_of(Block::VoidAir.id());
        Self::from_rows(rows, boxes, void_air, Block::Air.id())
    }
}

fn flags_of(definitions: &BlockDefinitions, state: BlockStateId) -> FactFlags {
    let block = definitions.block_index(state);
    let is = |known: Block| block == Some(known.id());
    let data = definitions.state(state).flags;
    let container = definitions
        .owner(state)
        .is_some_and(|entry| entry.container_slots.is_some());
    let mut flags = FactFlags::empty();
    flags.set(FactFlags::AIR, data.contains(BlockStateFlags::IS_AIR));
    flags.set(FactFlags::RAIL, RAILS.into_iter().any(is));
    flags.set(FactFlags::REDSTONE_WIRE, is(Block::RedstoneWire));
    flags.set(FactFlags::COMPARATOR, is(Block::Comparator));
    flags.set(
        FactFlags::REDSTONE_CONDUCTOR,
        data.contains(BlockStateFlags::REDSTONE_CONDUCTOR),
    );
    flags.set(FactFlags::ANALOG_OUTPUT, container);
    flags
}

fn wire_of(definitions: &BlockDefinitions, state: BlockStateId) -> DirectionSet {
    let mut sides = DirectionSet::default();
    let wire = definitions
        .entry(Block::RedstoneWire.id())
        .filter(|_| definitions.block_index(state) == Some(Block::RedstoneWire.id()));
    for side in Direction::ALL {
        if wire
            .and_then(|wire| wire.value_of(state, side.name()))
            .is_some_and(|value| !value.renders_to("none"))
        {
            sides.insert(side);
        }
    }
    sides
}

fn block_of_fluid(definitions: &BlockDefinitions, state: BlockStateId) -> BlockStateId {
    let Some(fluid) = definitions.state(state).fluid else {
        return BlockStateId::AIR;
    };
    let block = if fluid.fluid == Fluid::Water.id() {
        Block::Water
    } else if fluid.fluid == Fluid::Lava.id() {
        Block::Lava
    } else {
        return BlockStateId::AIR;
    };
    let Some(entry) = definitions.entry(block.id()) else {
        return BlockStateId::AIR;
    };
    let level = if fluid.source {
        0
    } else {
        match FluidState::FULL.saturating_sub(fluid.level) {
            0 => FluidState::FULL,
            level => level,
        }
    };
    entry
        .with(
            entry.default_state_id,
            FluidState::LEVEL,
            &PropertyValue::Int(i32::from(level)),
        )
        .unwrap_or(entry.default_state_id)
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_registry_fixtures::test_corpus;

    use super::*;

    #[test]
    fn wire_connects_reads_each_side_of_the_state() {
        let definitions: &BlockDefinitions = &test_corpus().0;
        let facts = BlockFacts::bake(definitions).unwrap();
        let wire = definitions.entry(Block::RedstoneWire.id()).unwrap();
        let state = [
            ("north", "side"),
            ("east", "none"),
            ("south", "up"),
            ("west", "none"),
        ]
        .into_iter()
        .try_fold(wire.default_state_id, |state, (side, value)| {
            wire.with_text(state, side, value)
        })
        .unwrap();

        let connected = [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
            Direction::Up,
        ]
        .map(|direction| facts.of(state).wire.contains(direction));

        assert_eq!(connected, [true, false, true, false, false]);
    }
}
