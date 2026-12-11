use mcrs_minecraft_chunk::LightStorage;

#[derive(Clone, Copy, Debug)]
pub struct SectionLightChange<'a> {
    pub sky: Option<&'a LightStorage>,
    pub block: Option<&'a LightStorage>,
}
