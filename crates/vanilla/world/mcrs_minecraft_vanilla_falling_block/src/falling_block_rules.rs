use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_falling_block::ConcretePairsError;
use mcrs_minecraft_falling_block::ConcreteTable;
use mcrs_minecraft_falling_block::FallingBlockTable;
use mcrs_minecraft_falling_block::PackConcretePairs;
use mcrs_minecraft_falling_block::Settings;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_registries::Registries;
use mcrs_voxel::BlockStateId;

#[derive(Debug, thiserror::Error)]
pub(crate) enum FallingBlockBakeError {
    #[error(
        "{0} is missing; the registries did not load, or FallingBlockPlugin comes before the \
         plugin that loads them"
    )]
    Missing(&'static str),
    #[error("the registries declare no {0} tags")]
    NoTags(&'static str),
    #[error("the concrete pairs do not load: {0}")]
    ConcretePairs(#[from] ConcretePairsError),
}

#[derive(Debug)]
pub(crate) struct FallingBlockRules {
    pub(crate) table: FallingBlockTable,
    pub(crate) settings: Settings,
    items: Box<[Option<Kind>]>,
}

impl FallingBlockRules {
    pub(crate) fn item_of(
        &self,
        definitions: &BlockDefinitions,
        state: BlockStateId,
    ) -> Option<Kind> {
        let block = definitions.block_index(state)?;
        self.items.get(block.index()).copied().flatten()
    }
}

pub(crate) fn bake_rules(
    settings: Settings,
    concrete_pairs: &[PackConcretePairs],
    blocks: &Blocks,
    items: &Items,
    registries: &Registries,
) -> Result<FallingBlockRules, FallingBlockBakeError> {
    let block_tags = registries
        .tags::<Block>()
        .ok_or(FallingBlockBakeError::NoTags("block"))?;
    let fluid_tags = registries
        .tags::<Fluid>()
        .ok_or(FallingBlockBakeError::NoTags("fluid"))?;
    let concrete = ConcreteTable::load(concrete_pairs, blocks)?;
    let mut block_items: Box<[Option<Kind>]> = vec![None; blocks.blocks().len()].into_boxed_slice();
    for item in items.iter() {
        let Some(block) = item
            .block_placer
            .and_then(|state| blocks.block_index(state))
        else {
            continue;
        };
        if let Some(slot @ None) = block_items.get_mut(block.index()) {
            *slot = Some(Kind(item.id.number()));
        }
    }
    Ok(FallingBlockRules {
        table: FallingBlockTable::new(blocks, &block_tags, &fluid_tags, &concrete),
        settings,
        items: block_items,
    })
}
