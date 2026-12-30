use mcrs_minecraft_block_key::{block_keys::Block, block_tag_keys as tags};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::TagKey;
use mcrs_voxel::BlockStateId;

use crate::definition::BlockDefinitions;

const KEEPING_TAGS: [TagKey<'static, Block>; 2] = [tags::COPPER_CHESTS, tags::COPPER_GOLEM_STATUES];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockEntityGroups(Box<[u8]>);

impl BlockEntityGroups {
    pub fn bake(definitions: &BlockDefinitions, registries: &Registries) -> Self {
        let mut groups = vec![0_u8; definitions.state_count()];
        if let Some(block_tags) = registries.tags::<Block>() {
            for (bit, key) in [1_u8, 2].into_iter().zip(KEEPING_TAGS) {
                let Some(tag) = block_tags.id(key) else {
                    continue;
                };
                for state in definitions.states() {
                    let tagged = definitions
                        .block_index(state)
                        .is_some_and(|block| block_tags.members(tag).any(|member| member == block));
                    if tagged && let Some(slot) = groups.get_mut(state.index()) {
                        *slot |= bit;
                    }
                }
            }
        }
        Self(groups.into_boxed_slice())
    }

    #[inline]
    pub fn keeps_block_entity(
        &self,
        definitions: &BlockDefinitions,
        old: BlockStateId,
        new: BlockStateId,
    ) -> bool {
        let groups = |state: BlockStateId| self.0.get(state.index()).copied().unwrap_or_default();
        definitions.block_index(old) == definitions.block_index(new)
            || groups(old) & groups(new) != 0
    }
}
