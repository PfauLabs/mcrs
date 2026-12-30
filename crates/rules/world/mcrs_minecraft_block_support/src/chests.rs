use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_block::chest::{Chest, ChestType};
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockEntry};
use mcrs_minecraft_block_key::{block_keys::Block, block_tag_keys as tags};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_volume::Unavailable;
use mcrs_voxel::{BlockPos, BlockStateId, StateTable};

const SIDES: [Direction; 4] = [
    Direction::West,
    Direction::East,
    Direction::North,
    Direction::South,
];
const COPPER_PATHS: [&str; 4] = [
    "copper_chest",
    "exposed_copper_chest",
    "weathered_copper_chest",
    "oxidized_copper_chest",
];
const VARIANTS: usize = ChestType::ALL.len() * Direction::HORIZONTAL.len() * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) block: u16,
    pub(crate) chest: Chest,
    waterlogged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Copper {
    stage: usize,
    waxed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ChestBlock {
    copper: Option<Copper>,
    type_property: PropertySet,
    states: [BlockStateId; VARIANTS],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Chests {
    rows: StateTable<Option<Row>>,
    blocks: Box<[ChestBlock]>,
}

impl Chests {
    pub(crate) fn bake(definitions: &BlockDefinitions, registries: &Registries) -> Self {
        let copper_chests: Vec<u16> = registries
            .tags::<Block>()
            .and_then(|tags| {
                let tag = tags.id(tags::COPPER_CHESTS)?;
                Some(tags.members(tag).map(Id::number).collect())
            })
            .unwrap_or_default();
        let mut rows = vec![None; definitions.state_count()];
        let mut blocks = Vec::new();
        for entry in definitions.blocks() {
            if Chest::of(entry, entry.default_state_id).is_none() {
                continue;
            }
            let Ok(block) = u16::try_from(blocks.len()) else {
                break;
            };
            let id = definitions.block_index(entry.default_state_id);
            let tagged = id.is_some_and(|id| copper_chests.contains(&id.number()));
            let mut states = [entry.default_state_id; VARIANTS];
            for state in (0..entry.state_count).filter_map(|offset| entry.state_at(offset)) {
                let Some(chest) = Chest::of(entry, state) else {
                    continue;
                };
                let waterlogged = entry.with_text(state, "waterlogged", "true") == Some(state);
                if let Some(slot) = rows.get_mut(state.index()) {
                    *slot = Some(Row {
                        block,
                        chest,
                        waterlogged,
                    });
                }
                if let Some(slot) = states.get_mut(variant(chest, waterlogged)) {
                    *slot = state;
                }
            }
            blocks.push(ChestBlock {
                copper: copper_of(entry).filter(|_| tagged),
                type_property: entry
                    .properties
                    .index_of("type")
                    .and_then(|index| PropertySet::EMPTY.with(index))
                    .unwrap_or_default(),
                states,
            });
        }
        let rows = StateTable::from_rows(rows, |row| {
            row.map(|row| (row.block, variant(row.chest, row.waterlogged)))
        })
        .unwrap_or_default();
        Self {
            rows,
            blocks: blocks.into_boxed_slice(),
        }
    }

    pub(crate) fn update(
        &self,
        state: BlockStateId,
        from: Direction,
        neighbour: BlockStateId,
    ) -> Option<BlockStateId> {
        let row = self.row(state)?;
        let joinable = self
            .row(neighbour)
            .filter(|other| self.can_join(row.block, other.block));
        let mut chest = row.chest;
        match joinable {
            Some(other)
                if chest.kind == ChestType::Single
                    && other.chest.facing == chest.facing
                    && other.chest.partner_direction() == Some(from.opposite()) =>
            {
                chest.kind = other.chest.kind.other();
            }
            None if chest.partner_direction() == Some(from) => chest.kind = ChestType::Single,
            _ => {}
        }
        let block = match joinable {
            Some(other) if chest.partner_direction() == Some(from) => other.block,
            _ => row.block,
        };
        Some(
            self.state_of(block, chest, row.waterlogged)
                .unwrap_or(state),
        )
    }

    pub(crate) fn adapt(
        &self,
        state: BlockStateId,
        at: BlockPos,
        listed: PropertySet,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Result<Option<BlockStateId>, Unavailable> {
        let Some(given) = self.row(state) else {
            return Ok(None);
        };
        let mut next = state;
        for side in SIDES {
            let neighbour = read(at + side.normal())?;
            next = self.update(next, side, neighbour).unwrap_or(next);
        }
        if let Some(row) = self.row(next)
            && self
                .blocks
                .get(usize::from(row.block))
                .is_some_and(|block| listed.intersects(block.type_property))
        {
            let chest = Chest {
                kind: given.chest.kind,
                ..row.chest
            };
            next = self
                .state_of(row.block, chest, row.waterlogged)
                .unwrap_or(next);
        }
        Ok(Some(next))
    }

    pub(crate) fn row(&self, state: BlockStateId) -> Option<Row> {
        self.rows.get(state).copied().flatten()
    }

    pub(crate) fn state_in(&self, row: Row, block: u16, chest: Chest) -> Option<BlockStateId> {
        self.state_of(block, chest, row.waterlogged)
    }

    fn state_of(&self, block: u16, chest: Chest, waterlogged: bool) -> Option<BlockStateId> {
        self.blocks
            .get(usize::from(block))?
            .states
            .get(variant(chest, waterlogged))
            .copied()
    }

    fn can_join(&self, first: u16, second: u16) -> bool {
        first == second || (self.copper(first).is_some() && self.copper(second).is_some())
    }

    pub(crate) fn merged(&self, first: u16, second: u16) -> Option<u16> {
        if first == second {
            return Some(first);
        }
        let (a, b) = self.copper(first).zip(self.copper(second))?;
        let merged = Some(Copper {
            stage: a.stage.min(b.stage),
            waxed: a.waxed && b.waxed,
        });
        self.blocks
            .iter()
            .position(|block| block.copper == merged)
            .and_then(|block| u16::try_from(block).ok())
    }

    fn copper(&self, block: u16) -> Option<Copper> {
        self.blocks.get(usize::from(block))?.copper
    }
}

fn variant(chest: Chest, waterlogged: bool) -> usize {
    let facing = Direction::HORIZONTAL
        .iter()
        .position(|&facing| facing == chest.facing)
        .unwrap_or_default();
    (chest.kind as usize * Direction::HORIZONTAL.len() + facing) * 2 + usize::from(waterlogged)
}

fn copper_of(entry: &BlockEntry) -> Option<Copper> {
    let path = entry.identifier.path();
    let bare = path.strip_prefix("waxed_");
    let stage = COPPER_PATHS
        .iter()
        .position(|known| *known == bare.unwrap_or(path))?;
    Some(Copper {
        stage,
        waxed: bare.is_some(),
    })
}
