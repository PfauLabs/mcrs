use crate::concrete_pairs::ConcreteTable;
use mcrs_minecraft_block::{
    block_schema::PropertyValue, definition::BlockDefinitions, definition::BlockStateFlags,
};
use mcrs_minecraft_block_key::{
    block_keys::Block, block_tag_keys, fluid_keys::Fluid, fluid_tag_keys,
};
use mcrs_minecraft_registries::Tags;
use mcrs_minecraft_resource::{TagKey, rl};
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockStateId, StateTable};

const WATERLOGGED: &str = "waterlogged";

#[derive(Clone, Copy, Debug)]
struct TagFlag<T> {
    tag: T,
    flag: StateFlags,
}

const TAG_FLAGS: [TagFlag<TagKey<'static, Block>>; 2] = [
    TagFlag {
        tag: BREAKS_AFTER_FALL,
        flag: StateFlags::BREAKS_AFTER_FALL,
    },
    TagFlag {
        tag: block_tag_keys::ANVIL,
        flag: StateFlags::ANVIL,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GravityRow {
    gravity: Option<Id<Block>>,
    free: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GravityStates {
    rows: StateTable<GravityRow>,
}

impl GravityStates {
    #[must_use]
    pub fn new(definitions: &BlockDefinitions, block_tags: &Tags<Block>) -> Self {
        let fire = block_tags.id(block_tag_keys::FIRE);
        let falling = block_tags.id(GRAVITY_BLOCKS);
        let rows = definitions.states().map(|id| {
            let block = definitions.block_index(id);
            let tagged = |tag: Option<_>| {
                tag.zip(block)
                    .is_some_and(|(tag, block)| block_tags.contains(tag, block))
            };
            let is = |key: Block| block == Some(key.id());
            GravityRow {
                gravity: block.filter(|_| tagged(falling)),
                free: tagged(fire)
                    || definitions
                        .state(id)
                        .flags
                        .contains(BlockStateFlags::REPLACEABLE)
                    || is(Block::Water)
                    || is(Block::Lava),
            }
        });
        let rows = StateTable::from_rows(rows, |row| (row.gravity.map(Id::number), row.free))
            .unwrap_or_default();
        Self { rows }
    }

    #[must_use]
    pub fn gravity_block(&self, state: BlockStateId) -> Option<Id<Block>> {
        self.rows.get(state).and_then(|row| row.gravity)
    }

    #[must_use]
    pub(crate) fn is_free(&self, state: BlockStateId) -> bool {
        self.rows.get(state).is_some_and(|row| row.free)
    }

    #[must_use]
    pub fn falls(&self, state: BlockStateId, below: BlockStateId) -> bool {
        self.gravity_block(state).is_some() && self.is_free(below)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StateRow {
    flags: StateFlags,
    dry: i16,
    wet: i16,
    concrete: Option<BlockStateId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FallingBlockTable {
    rows: StateTable<StateRow>,
    air: BlockStateId,
    water: BlockStateId,
    gravity: GravityStates,
}

impl FallingBlockTable {
    #[must_use]
    pub fn new(
        definitions: &BlockDefinitions,
        block_tags: &Tags<Block>,
        fluid_tags: &Tags<Fluid>,
        concrete: &ConcreteTable,
    ) -> Self {
        let tag_flags: Vec<TagFlag<_>> = TAG_FLAGS
            .iter()
            .filter_map(|tag_flag| {
                Some(TagFlag {
                    tag: block_tags.id(tag_flag.tag)?,
                    flag: tag_flag.flag,
                })
            })
            .collect();
        let water_tag = fluid_tags.id(fluid_tag_keys::WATER);
        let rows = definitions.states().map(|id| {
            let data = definitions.state(id);
            let block = definitions.block_index(id);
            let holds_water = data.fluid.is_some_and(|fluid| {
                water_tag.is_some_and(|tag| fluid_tags.contains(tag, fluid.fluid))
            });
            let mut flags = StateFlags::default();
            for tag_flag in &tag_flags {
                flags.insert_if(
                    tag_flag.flag,
                    block.is_some_and(|block| block_tags.contains(tag_flag.tag, block)),
                );
            }
            let is = |key: Block| block == Some(key.id());
            flags.insert_if(StateFlags::HOLDS_WATER, holds_water);
            flags.insert_if(
                StateFlags::WATER_SOURCE,
                holds_water && data.fluid.is_some_and(|fluid| fluid.source),
            );
            flags.insert_if(StateFlags::MOVING_PISTON, is(Block::MovingPiston));
            let owner = definitions.owner(id);
            let waterlogged = |value| {
                owner
                    .and_then(|entry| entry.with(id, WATERLOGGED, &PropertyValue::Bool(value)))
                    .unwrap_or(id)
            };
            StateRow {
                flags,
                dry: delta(id, waterlogged(false)),
                wet: delta(id, waterlogged(true)),
                concrete: block
                    .and_then(|block| concrete.concrete(block))
                    .map(|block| definitions.default_state_of(block)),
            }
        });
        let rows = StateTable::from_rows(rows, |row| {
            (
                row.flags.bits(),
                row.dry,
                row.wet,
                row.concrete.map(BlockStateId::number),
            )
        })
        .unwrap_or_default();
        Self {
            rows,
            air: definitions.default_state_of(Block::Air.id()),
            water: definitions.default_state_of(Block::Water.id()),
            gravity: GravityStates::new(definitions, block_tags),
        }
    }

    #[must_use]
    pub fn is_free(&self, state: BlockStateId) -> bool {
        self.gravity.is_free(state)
    }

    #[must_use]
    pub fn holds_water(&self, state: BlockStateId) -> bool {
        self.flags(state).contains(StateFlags::HOLDS_WATER)
    }

    #[must_use]
    pub fn is_concrete_powder(&self, state: BlockStateId) -> bool {
        self.row(state).is_some_and(|row| row.concrete.is_some())
    }

    pub(crate) fn flags(&self, state: BlockStateId) -> StateFlags {
        self.row(state).map(|row| row.flags).unwrap_or_default()
    }

    pub(crate) fn dry(&self, state: BlockStateId) -> BlockStateId {
        self.row(state)
            .and_then(|row| self.shifted(state, row.dry))
            .unwrap_or(state)
    }

    pub(crate) fn wet(&self, state: BlockStateId) -> BlockStateId {
        self.row(state)
            .and_then(|row| self.shifted(state, row.wet))
            .unwrap_or(state)
    }

    pub(crate) fn concrete(&self, state: BlockStateId) -> Option<BlockStateId> {
        self.row(state).and_then(|row| row.concrete)
    }

    pub(crate) fn leftover(&self, state: BlockStateId) -> BlockStateId {
        if self.holds_water(state) {
            self.water
        } else {
            self.air
        }
    }

    fn row(&self, state: BlockStateId) -> Option<&StateRow> {
        self.rows.get(state)
    }

    fn shifted(&self, state: BlockStateId, delta: i16) -> Option<BlockStateId> {
        let number = state.number().checked_add_signed(delta)?;
        BlockStateId::checked(number, self.rows.len())
    }
}

pub const GRAVITY_BLOCKS: TagKey<'static, Block> = TagKey::new(rl!("mcrs:gravity_blocks"));
pub const BREAKS_AFTER_FALL: TagKey<'static, Block> = TagKey::new(rl!("mcrs:breaks_after_fall"));

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct StateFlags: u16 {
        const BREAKS_AFTER_FALL = 1 << 0;
        const HOLDS_WATER = 1 << 1;
        const WATER_SOURCE = 1 << 2;
        const MOVING_PISTON = 1 << 3;
        const ANVIL = 1 << 4;
    }
}

impl StateFlags {
    pub(crate) fn insert_if(&mut self, flag: Self, condition: bool) {
        if condition {
            self.insert(flag);
        }
    }
}

fn delta(from: BlockStateId, to: BlockStateId) -> i16 {
    i16::try_from(i32::from(to.number()) - i32::from(from.number())).unwrap_or(0)
}
