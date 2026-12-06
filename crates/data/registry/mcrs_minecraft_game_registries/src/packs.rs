pub const DATAPACK_REPORT: &str = "mcrs/reports/datapack.json";

pub const REGISTRY_REPORT: &str = "mcrs/reports/registries.json";

#[derive(Clone, Copy)]
pub struct Reports<'a> {
    pub datapack: &'a [u8],
    pub registries: &'a [u8],
}
