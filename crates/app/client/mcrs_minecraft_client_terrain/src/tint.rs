use std::sync::Arc;

use bevy::ecs::resource::Resource;

use mcrs_minecraft_client_column::Columns;
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_minecraft_volume::BiomeVolume;
use mcrs_voxel::ColumnPos;
use mcrs_voxel::{BlockPos, SectionPos};

use mcrs_minecraft_biome::GrassColorModifier;
use mcrs_minecraft_biome::biome_climate;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_codec::HexRgb;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource_set::colormap::{load_colormap, sample_colormap};
use mcrs_minecraft_resource_set::resource_set::ResourceSet;

use mcrs_minecraft_mesh_format::tint::BIOME_TINTS;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct BiomeTint {
    grass: Grass,
    foliage: u32,
    dry_foliage: u32,
    water: u32,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Grass {
    Color(u32),
    Swamp,
}

const SWAMP_DARK: u32 = 0x4c763c;
const SWAMP_LIGHT: u32 = 0x6a5d39;

impl BiomeTint {
    fn grass_at(&self, x: i32, z: i32) -> u32 {
        match self.grass {
            Grass::Color(color) => color,
            Grass::Swamp => {
                let ground =
                    biome_climate::biome_info_noise(f64::from(x) * 0.0225, f64::from(z) * 0.0225);
                if (ground as f32) < -0.1 {
                    SWAMP_DARK
                } else {
                    SWAMP_LIGHT
                }
            }
        }
    }

    fn layers_at(&self, x: i32, z: i32) -> [u32; BIOME_TINTS.len()] {
        [
            self.grass_at(x, z),
            self.foliage,
            self.dry_foliage,
            self.water,
        ]
    }

    #[must_use]
    pub fn rgb_for(
        &self,
        tint: mcrs_minecraft_mesh_format::tint::Tint,
        x: i32,
        z: i32,
    ) -> [f32; 3] {
        let hex = match tint {
            mcrs_minecraft_mesh_format::tint::Tint::Grass => self.grass_at(x, z),
            mcrs_minecraft_mesh_format::tint::Tint::Foliage => self.foliage,
            mcrs_minecraft_mesh_format::tint::Tint::DryFoliage => self.dry_foliage,
            mcrs_minecraft_mesh_format::tint::Tint::Water => self.water,
            _ => 0xff_ffff,
        };
        [
            ((hex >> 16) & 0xff) as f32 / 255.0,
            ((hex >> 8) & 0xff) as f32 / 255.0,
            (hex & 0xff) as f32 / 255.0,
        ]
    }
}

#[derive(Resource, Clone, Debug)]
pub struct BiomeTints(Arc<[BiomeTint]>);

impl Default for BiomeTints {
    fn default() -> Self {
        Self(Arc::from(Vec::new()))
    }
}

impl std::ops::Deref for BiomeTints {
    type Target = [BiomeTint];

    fn deref(&self) -> &[BiomeTint] {
        &self.0
    }
}

pub fn derive_tints(
    pack: &ResourceSet,
    registries: &Registries,
) -> Option<(BiomeTints, Vec<String>)> {
    let registry = registries.registry::<BiomeFile>()?;
    let mut failures = Vec::new();
    let grass_map = noted(load_colormap(pack, "grass"), &mut failures);
    let foliage_map = noted(load_colormap(pack, "foliage"), &mut failures);
    let dry_foliage_map = noted(load_colormap(pack, "dry_foliage"), &mut failures);
    let tints: Arc<[BiomeTint]> = registry
        .iter()
        .map(|(_, name, biome)| {
            let (temperature, downfall, effects) =
                (biome.temperature, biome.downfall, &biome.effects);
            let tint = effects
                .water_color
                .ok_or_else(|| format!("{name}: has no water colour"))
                .map(|water| {
                    let from_map = |map: &Option<Vec<u8>>| {
                        sample_colormap(map.as_deref(), temperature, downfall)
                    };
                    let base_grass = effects
                        .grass_color
                        .map_or_else(|| from_map(&grass_map), |HexRgb(c)| c);
                    let grass = match effects.grass_color_modifier {
                        GrassColorModifier::None => Grass::Color(base_grass),
                        GrassColorModifier::DarkForest => {
                            Grass::Color(((base_grass & 0xfefefe) + 0x28340a) >> 1)
                        }
                        GrassColorModifier::Swamp => Grass::Swamp,
                    };
                    BiomeTint {
                        grass,
                        foliage: effects
                            .foliage_color
                            .map_or_else(|| from_map(&foliage_map), |HexRgb(c)| c),
                        dry_foliage: effects
                            .dry_foliage_color
                            .map_or_else(|| from_map(&dry_foliage_map), |HexRgb(c)| c),
                        water: water.0,
                    }
                });
            noted(tint, &mut failures).unwrap_or(BiomeTint {
                grass: Grass::Color(0xffffff),
                foliage: 0xffffff,
                dry_foliage: 0xffffff,
                water: 0xffffff,
            })
        })
        .collect();
    Some((BiomeTints(tints), failures))
}

fn noted<T, E: ToString>(result: Result<T, E>, failures: &mut Vec<String>) -> Option<T> {
    result
        .map_err(|reason| failures.push(reason.to_string()))
        .ok()
}

pub fn tint_column(
    store: &(impl Columns + BiomeVolume),
    tints: &[BiomeTint],
    column: ColumnPos,
) -> Vec<u8> {
    const SIZE: usize = SECTION_SIZE;
    let mut out = vec![0u8; SIZE * SIZE * 4 * BIOME_TINTS.len()];
    for z in 0..SIZE {
        for x in 0..SIZE {
            let biome = surface_biome(store, column, x, z);
            let world_x = column.x * SIZE as i32 + x as i32;
            let world_z = column.z * SIZE as i32 + z as i32;
            let layers = tints
                .get(biome as usize)
                .map_or([0xffffff; BIOME_TINTS.len()], |tint| {
                    tint.layers_at(world_x, world_z)
                });
            for (layer, color) in layers.into_iter().enumerate() {
                let offset = (layer * SIZE * SIZE + z * SIZE + x) * 4;
                if let Some(pixel) = out.get_mut(offset..offset + 4) {
                    pixel.copy_from_slice(&[
                        (color >> 16) as u8,
                        (color >> 8) as u8,
                        color as u8,
                        255,
                    ]);
                }
            }
        }
    }
    out
}

fn surface_biome(
    store: &(impl Columns + BiomeVolume),
    column: ColumnPos,
    x: usize,
    z: usize,
) -> u16 {
    let Some(extent) = store.extent() else {
        return 0;
    };
    for step in (0..extent.sections().get()).rev() {
        let sy = extent.min_section_y() + step as i32;
        if store
            .stored_section(SectionPos::new(column.x, sy, column.z))
            .is_some()
        {
            let size = SECTION_SIZE as i32;
            let at = BlockPos::new(
                column.x * size + x as i32,
                sy * size + size - 1,
                column.z * size + z as i32,
            );
            return store.biome_at(at).unwrap_or(0);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_chunk::section::Biomes;
    use mcrs_minecraft_chunk::{PalettedContainer, SectionKind};
    use mcrs_minecraft_client_column::{Column, Section};
    use mcrs_minecraft_client_column_cache::ColumnStore;
    use mcrs_minecraft_mesh_format::pack::SECTION_VOLUME;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_resource::ResourceLocationBuf;
    use mcrs_minecraft_volume::ColumnLayout;
    use std::sync::LazyLock;

    fn tints_of(biome: &str) -> BiomeTint {
        static TINTS: LazyLock<BiomeTints> = LazyLock::new(|| {
            let (tints, failures) = derive_tints(ResourceSet::corpus().unwrap(), test_registries())
                .expect("the corpus holds biomes");
            assert!(failures.is_empty(), "{failures:?}");
            tints
        });
        let id = test_registries()
            .registry::<BiomeFile>()
            .unwrap()
            .by_name(&ResourceLocationBuf::read(biome).unwrap())
            .unwrap_or_else(|| panic!("{biome} is a biome"));
        TINTS[id.index()]
    }

    mod jar {
        use super::*;

        #[test]
        fn tints_come_from_the_loaded_biome_column() {
            assert_eq!(
                ["plains", "swamp", "beta_desert"]
                    .map(|name| tints_of(&format!("minecraft:{name}"))),
                [
                    BiomeTint {
                        grass: Grass::Color(0x91bd59),
                        foliage: 0x77ab2f,
                        dry_foliage: 0xa37546,
                        water: 0x3f76e4,
                    },
                    BiomeTint {
                        grass: Grass::Swamp,
                        foliage: 0x6a7039,
                        dry_foliage: 0x7b5334,
                        water: 0x617b64,
                    },
                    BiomeTint {
                        grass: Grass::Color(0xbfb755),
                        foliage: 0xaea42a,
                        dry_foliage: 0xa38046,
                        water: 0x3f76e4,
                    },
                ]
            );
        }

        #[test]
        fn biome_tints_read_the_resource_pack() {
            a_biome_without_a_colour_of_its_own_is_tinted_from_the_colormap();
            a_biome_that_names_its_own_colour_takes_it_over_the_colormap();
            dark_forest_grass_is_its_colormap_colour_pulled_toward_a_dark_green();
            swamp_grass_is_one_of_two_colours_by_where_it_grows();
        }
    }

    fn a_biome_without_a_colour_of_its_own_is_tinted_from_the_colormap() {
        let plains = tints_of("minecraft:plains");
        assert_eq!(
            plains.grass,
            Grass::Color(0x91bd59),
            "plains grass is the colormap texel at its temperature and downfall"
        );
        assert_eq!(plains.foliage, 0x77ab2f);
    }

    fn a_biome_that_names_its_own_colour_takes_it_over_the_colormap() {
        let swamp = tints_of("minecraft:swamp");
        assert_eq!(
            swamp.foliage, 0x6a7039,
            "the swamp names its foliage colour outright"
        );
        assert_eq!(swamp.water, 0x617b64, "and its water colour");
        assert_eq!(swamp.dry_foliage, 0x7b5334, "and its dry foliage colour");
    }

    fn dark_forest_grass_is_its_colormap_colour_pulled_toward_a_dark_green() {
        let base = sample_colormap(
            load_colormap(ResourceSet::corpus().unwrap(), "grass")
                .ok()
                .as_deref(),
            0.7,
            0.8,
        );
        assert_eq!(
            tints_of("minecraft:dark_forest").grass,
            Grass::Color(((base & 0xfefefe) + 0x28340a) >> 1)
        );
    }

    fn swamp_grass_is_one_of_two_colours_by_where_it_grows() {
        let swamp = tints_of("minecraft:swamp");
        let seen: std::collections::BTreeSet<u32> = (0..64)
            .flat_map(|x| (0..64).map(move |z| (x * 16, z * 16)))
            .map(|(x, z)| swamp.grass_at(x, z))
            .collect();
        assert_eq!(seen, [SWAMP_DARK, SWAMP_LIGHT].into_iter().collect());
    }

    fn section_holding(biomes: PalettedContainer<u8, { Biomes::SIZE }>) -> Section {
        Section {
            blocks: Box::new([mcrs_minecraft_client_column::AIR; SECTION_VOLUME]),
            biomes,
            states: vec![mcrs_minecraft_client_column::AIR],
        }
    }

    #[test]
    fn the_tint_reads_the_biome_of_the_top_block_of_the_highest_section() {
        let mut cells = vec![2u8; Biomes::ENTRY_COUNT];
        cells[Biomes::index(3, 15, 7)] = 1;
        cells[Biomes::index(3, 0, 7)] = 5;
        let highest = section_holding(PalettedContainer::from_cells(&cells).unwrap());
        let lower = section_holding(PalettedContainer::Homogeneous(3));

        let extent = ColumnLayout::new(0, 3).expect("a column extent");
        let column = ColumnPos::new(0, 0);
        let mut store = ColumnStore::default();
        store.enter(extent);
        store.insert(
            column,
            Column::unlit(0, vec![Some(lower), Some(highest), None]),
        );

        assert_eq!(surface_biome(&store, column, 3, 7), 1);
        assert_eq!(surface_biome(&store, column, 4, 7), 2);
    }
}
