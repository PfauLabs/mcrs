use crate::component::PaintingVariant;
use crate::component::common::WireRef;
use crate::harness::{Sample, entry};
use mcrs_minecraft_registries::Ref;

impl Sample for PaintingVariant {
    fn nbt_tags(&self) -> Vec<(&'static str, u8)> {
        vec![("", mcrs_minecraft_nbt::STRING_ID)]
    }

    fn samples() -> Vec<Self> {
        vec![PaintingVariant(WireRef(Ref::Id(entry("kebab"))))]
    }
}
