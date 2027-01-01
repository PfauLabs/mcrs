use mcrs_minecraft_nbt::Compound;

#[derive(Clone, Debug, Default)]
pub struct PredicateScratch {
    pub(crate) block_entity: Compound,
    pub(crate) entity: Compound,
    pub(crate) nested_matches: u32,
}

impl PredicateScratch {
    pub fn block_entity(&mut self) -> &mut Compound {
        &mut self.block_entity
    }
}
