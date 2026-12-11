use mcrs_minecraft_chunk::LightStorage;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SectionLight {
    pub sky: LightStorage,
    pub block: LightStorage,
}
