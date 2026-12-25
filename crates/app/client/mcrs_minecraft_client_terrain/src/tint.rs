use std::sync::Arc;

use bevy::ecs::resource::Resource;

use mcrs_minecraft_biome::GrassColorModifier;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_codec::HexRgb;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_set::colormap::{Colormap, ColormapKind};
use mcrs_minecraft_resource_set::resource_set::ResourceSet;

use mcrs_minecraft_mesh::{BiomeTint, Grass};
use mcrs_minecraft_mesh_format::tint::WHITE;

#[derive(Resource, Clone, PartialEq, Debug)]
pub struct BiomeTints {
    table: Arc<[BiomeTint]>,
    plains: BiomeTint,
}

const NO_TINT: BiomeTint = BiomeTint {
    grass: Grass::Color(WHITE),
    foliage: WHITE,
    dry_foliage: WHITE,
    water: WHITE,
};

impl BiomeTints {
    #[must_use]
    pub fn plains(&self) -> BiomeTint {
        self.plains
    }
}

impl Default for BiomeTints {
    fn default() -> Self {
        Self {
            table: Arc::from(Vec::new()),
            plains: NO_TINT,
        }
    }
}

impl std::ops::Deref for BiomeTints {
    type Target = [BiomeTint];

    fn deref(&self) -> &[BiomeTint] {
        &self.table
    }
}

pub fn derive_tints(
    pack: &ResourceSet,
    registries: &Registries,
) -> Option<(BiomeTints, Vec<String>)> {
    let registry = registries.registry::<BiomeFile>()?;
    let mut unreadable = Vec::new();
    let colormap = |kind, errors: &mut _| Colormap::load(pack, kind, errors);
    let grass_map = colormap(ColormapKind::Grass, &mut unreadable);
    unreadable.clear();
    let foliage_map = colormap(ColormapKind::Foliage, &mut unreadable);
    let dry_foliage_map = colormap(ColormapKind::DryFoliage, &mut unreadable);
    let mut failures: Vec<String> = unreadable.iter().map(ToString::to_string).collect();
    let tint_of = |name: &ResourceLocationBuf, biome: &BiomeFile| {
        let (temperature, downfall, effects) = (biome.temperature, biome.downfall, &biome.effects);
        effects
            .water_color
            .ok_or_else(|| format!("no tint for {name}: has no water colour"))
            .map(|water| {
                let from_map = |map: &Colormap| map.sample(temperature, downfall);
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
            })
    };
    let plains = registry
        .iter()
        .find(|(_, name, _)| name.as_str() == "minecraft:plains")
        .and_then(|(_, name, biome)| tint_of(name, biome).ok())
        .unwrap_or(NO_TINT);
    let table = registry
        .iter()
        .map(|(_, name, biome)| {
            tint_of(name, biome).unwrap_or_else(|failure| {
                failures.push(failure);
                plains
            })
        })
        .collect();
    Some((BiomeTints { table, plains }, failures))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_mesh_format::tint::Tint;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_wire::Hex;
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
        fn the_four_colours_of_each_biome_are_those_of_the_client() {
            #[derive(serde::Deserialize)]
            struct Fixture {
                biomes: Vec<(String, String, String, String, String)>,
            }

            let recorded: Fixture =
                serde_json::from_str(&mcrs_minecraft_fixtures::fixture("biome_tint").text())
                    .unwrap();
            let mut actual = Vec::new();
            let mut expected = Vec::new();
            for (name, grass, foliage, dry_foliage, water) in &recorded.biomes {
                let tints = tints_of(name);
                let colors = [Tint::Grass, Tint::Foliage, Tint::DryFoliage, Tint::Water]
                    .map(|tint| tints.color(tint, 0, 0));
                actual.push((name, colors));
                expected.push((
                    name,
                    [grass, foliage, dry_foliage, water]
                        .map(|color| Hex::parse_u32(color).unwrap()),
                ));
            }
            assert_eq!(actual, expected);
        }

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
        let base = Colormap::load(
            ResourceSet::corpus().unwrap(),
            ColormapKind::Grass,
            &mut Vec::new(),
        )
        .sample(0.7, 0.8);
        assert_eq!(
            tints_of("minecraft:dark_forest").grass,
            Grass::Color(((base & 0xfefefe) + 0x28340a) >> 1)
        );
    }
}
