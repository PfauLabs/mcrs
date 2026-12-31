use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_resource_id::Id;

const OPERATOR_BLOCKS: [Block; 7] = [
    Block::CommandBlock,
    Block::ChainCommandBlock,
    Block::RepeatingCommandBlock,
    Block::StructureBlock,
    Block::Jigsaw,
    Block::TestBlock,
    Block::TestInstanceBlock,
];

#[must_use]
pub fn is_operator_block(block: Id<Block>) -> bool {
    OPERATOR_BLOCKS
        .iter()
        .any(|operator| operator.id() == block)
}
