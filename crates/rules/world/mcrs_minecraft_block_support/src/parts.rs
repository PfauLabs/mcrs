use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_behaviour::OtherPart;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_volume::Unavailable;
use mcrs_voxel::{BlockPos, BlockStateId, StateTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part {
    block: Id<Block>,
    toward_other: Direction,
    main: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockParts(StateTable<Option<Part>>);

impl BlockParts {
    #[must_use]
    pub fn bake(definitions: &BlockDefinitions) -> Self {
        let rows = definitions
            .states()
            .map(|state| part_of(definitions, state));
        let table = StateTable::from_rows(rows, |part| {
            part.map(|part| (part.block.number(), part.toward_other as u8, part.main))
        });
        Self(table.unwrap_or_default())
    }

    pub(crate) fn other(
        &self,
        at: BlockPos,
        state: BlockStateId,
        mut read: impl FnMut(BlockPos) -> Result<BlockStateId, Unavailable>,
    ) -> Option<OtherPart> {
        let part = self.part(state)?;
        let pos = at + part.toward_other.normal();
        let state = read(pos).ok()?;
        let answer = self.part(state)?;
        let pairs =
            answer.block == part.block && answer.toward_other == part.toward_other.opposite();
        pairs.then_some(OtherPart {
            pos,
            state,
            hit_is_main: part.main,
        })
    }

    fn part(&self, state: BlockStateId) -> Option<Part> {
        self.0.get(state).copied().flatten()
    }
}

fn part_of(definitions: &BlockDefinitions, state: BlockStateId) -> Option<Part> {
    let block = definitions.block_index(state)?;
    let entry = definitions.owner(state)?;
    let is = |property: &str, text: &str| {
        entry
            .value_of(state, property)
            .is_some_and(|value| value.renders_to(text))
    };
    let facing = || {
        Direction::ALL
            .into_iter()
            .find(|direction| is("facing", direction.name()))
    };
    let (toward_other, main) = if is("half", "upper") {
        (Direction::Down, true)
    } else if is("half", "lower") {
        (Direction::Up, false)
    } else if is("part", "foot") {
        (facing()?, true)
    } else if is("part", "head") {
        (facing()?.opposite(), false)
    } else {
        return None;
    };
    Some(Part {
        block,
        toward_other,
        main,
    })
}
