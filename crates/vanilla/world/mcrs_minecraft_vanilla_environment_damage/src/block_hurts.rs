use mcrs_minecraft_block::definition::{BlockEntry, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_engine_damage::damage_type_id;
use mcrs_minecraft_entity_data_key::damage_type_keys;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_voxel::{BlockStateId, StateTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BlockHurt {
    Nothing,
    Fire,
    SoulFire,
    Lava,
    Cactus,
    Campfire,
    SoulCampfire,
    SweetBerryBush,
    MagmaBlock,
    Cauldron { emptied: BlockStateId },
    PowderSnow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HurtTypes {
    pub(crate) on_fire: Option<u32>,
    pub(crate) in_fire: Option<u32>,
    pub(crate) lava: Option<u32>,
    pub(crate) cactus: Option<u32>,
    pub(crate) campfire: Option<u32>,
    pub(crate) sweet_berry_bush: Option<u32>,
    pub(crate) hot_floor: Option<u32>,
}

pub(crate) struct BlockHurts {
    pub(crate) types: HurtTypes,
    states: StateTable<BlockHurt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum BlockHurtsError {
    #[error("the resource {0} is not installed")]
    Missing(&'static str),
    #[error("the block states do not fit one table")]
    TooManyRows,
}

impl BlockHurts {
    pub(crate) fn bake(
        blocks: &Blocks,
        registries: &CurrentRegistries,
    ) -> Result<Self, BlockHurtsError> {
        let id = |key| damage_type_id(registries, key);
        let rows = blocks.states().map(|state| block_hurt(blocks, state));
        Ok(Self {
            types: HurtTypes {
                on_fire: id(damage_type_keys::ON_FIRE),
                in_fire: id(damage_type_keys::IN_FIRE),
                lava: id(damage_type_keys::LAVA),
                cactus: id(damage_type_keys::CACTUS),
                campfire: id(damage_type_keys::CAMPFIRE),
                sweet_berry_bush: id(damage_type_keys::SWEET_BERRY_BUSH),
                hot_floor: id(damage_type_keys::HOT_FLOOR),
            },
            states: StateTable::from_rows(rows, |row| *row).ok_or(BlockHurtsError::TooManyRows)?,
        })
    }

    pub(crate) fn of(&self, state: BlockStateId) -> BlockHurt {
        self.states
            .get(state)
            .copied()
            .unwrap_or(BlockHurt::Nothing)
    }
}

fn block_hurt(blocks: &Blocks, state: BlockStateId) -> BlockHurt {
    let Some(entry) = blocks.owner(state) else {
        return BlockHurt::Nothing;
    };
    let has = |property: &str, text: &str| {
        entry
            .value_of(state, property)
            .is_some_and(|value| value.renders_to(text))
    };
    let is = |block: Block| blocks.block_index(state) == Some(block.id());
    if is(Block::Fire) {
        BlockHurt::Fire
    } else if is(Block::SoulFire) {
        BlockHurt::SoulFire
    } else if is(Block::LavaCauldron) {
        BlockHurt::Lava
    } else if is(Block::Cactus) {
        BlockHurt::Cactus
    } else if is(Block::Campfire) && has("lit", "true") {
        BlockHurt::Campfire
    } else if is(Block::SoulCampfire) && has("lit", "true") {
        BlockHurt::SoulCampfire
    } else if is(Block::SweetBerryBush) && !has("age", "0") {
        BlockHurt::SweetBerryBush
    } else if is(Block::MagmaBlock) {
        BlockHurt::MagmaBlock
    } else if is(Block::WaterCauldron) || is(Block::PowderSnowCauldron) {
        BlockHurt::Cauldron {
            emptied: emptied(blocks, entry, state),
        }
    } else if is(Block::PowderSnow) {
        BlockHurt::PowderSnow
    } else {
        BlockHurt::Nothing
    }
}

fn emptied(blocks: &Blocks, entry: &BlockEntry, state: BlockStateId) -> BlockStateId {
    let lower = entry
        .value_of(state, LEVEL)
        .and_then(|level| level.to_text().parse::<u8>().ok())
        .and_then(|level| level.checked_sub(1));
    lower
        .and_then(|level| {
            blocks.entry(Block::WaterCauldron.id())?.with_text(
                blocks.default_state_of(Block::WaterCauldron.id()),
                LEVEL,
                &level.to_string(),
            )
        })
        .unwrap_or_else(|| blocks.default_state_of(Block::Cauldron.id()))
}

const LEVEL: &str = "level";
