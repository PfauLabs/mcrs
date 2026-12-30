use mcrs_minecraft_chunk::PalettedContainer;
use mcrs_minecraft_client_column::Section;

pub fn air_section(biome: u8) -> Section {
    Section {
        biomes: PalettedContainer::Homogeneous(biome),
        blocks: None,
    }
}
