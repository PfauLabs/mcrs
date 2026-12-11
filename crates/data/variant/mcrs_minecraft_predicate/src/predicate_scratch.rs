use mcrs_minecraft_nbt::nbt_tag::NbtCompound;

#[derive(Clone, Debug, Default)]
pub struct PredicateScratch {
    pub(crate) block_entity: NbtCompound,
    pub(crate) entity: NbtCompound,
    pub(crate) nested_matches: u32,
}

impl PredicateScratch {
    pub fn block_entity(&mut self) -> &mut NbtCompound {
        &mut self.block_entity
    }
}
