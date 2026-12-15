use mcrs_minecraft_biome::source::MultiNoiseBiomeEntry;
use mcrs_minecraft_biome::zoom::FiddleCache;
use mcrs_minecraft_registry_fixtures::biomes_of;
use mcrs_minecraft_registry_fixtures::{preset_ids, registry_numbered_as};
use mcrs_minecraft_worldgen_seed_map::BiomeBuffers;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use mcrs_minecraft_biome::climate::{ClimateParameters, TargetPoint};
use mcrs_minecraft_biome::overworld_preset::overworld_parameter_list;
use mcrs_minecraft_biome::parameter_list::{MultiNoiseBiomeSourceParameterList, Preset};
use mcrs_minecraft_biome::source::MultiNoiseBiomeSource;
use mcrs_minecraft_biome::zoom::{obfuscate_seed, quart_cell};
use mcrs_minecraft_registries::Diagnostics;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_voxel::{BlockPos, ColumnPos};

use glam::IVec3;

use crate::fault::Checked;
use crate::fault::OrFault;
use mcrs_minecraft_noise::sample_grid::{GridStep, SampleGrid};
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
use mcrs_minecraft_worldgen_density_function::{
    CONTINENTS, DEPTH, EROSION, RIDGES, TEMPERATURE, VEGETATION,
};
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_seed_map::BiomeGrid;
use mcrs_minecraft_worldgen_seed_map::{
    BiomeNames, BiomeTableError, MultiNoiseBiomeTable, UnknownEntry, climate_target_at,
};
use mcrs_minecraft_worldgen_seed_map::{
    ClimateBox, ClimateSampleError, ColumnBiomes, column_biome_palettes, multi_noise_grid,
    multi_noise_palettes,
};
use mcrs_minecraft_worldgen_terrain::PresetBiomeTables;

struct NameList(Vec<String>);

impl NameList {
    fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        NameList(names.into_iter().map(str::to_owned).collect())
    }
}

impl BiomeNames for NameList {
    fn biome_named(&self, name: ResourceLocation<'_>) -> Result<Id<Biome>, UnknownEntry> {
        self.0
            .iter()
            .position(|held| name == held.as_str())
            .and_then(|number| Id::checked(u16::try_from(number).ok()?, self.0.len()))
            .ok_or_else(|| UnknownEntry {
                registry: mcrs_minecraft_worldgen_key::registry_keys::BIOME
                    .location()
                    .into(),
                name: name.to_string(),
            })
    }
}

fn y_sections() -> Vec<i32> {
    (-4..20).collect()
}

#[test]
fn the_overworld_parameter_list_builds_the_overworld_table() {
    const STEPS: [f32; 5] = [-1.0, -0.5, 0.0, 0.5, 1.0];
    const DEPTHS: [f32; 5] = [-0.5, 0.0, 0.2, 0.55, 1.0];
    let ids = preset_ids();
    let table = MultiNoiseBiomeTable::of_preset(
        Preset::Overworld,
        biomes_of(&registry_numbered_as(&ids).unwrap()).unwrap(),
    )
    .expect("the overworld preset resolves");
    assert_eq!(table.len(), overworld_parameter_list().len());

    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    for index in 0..STEPS.len().pow(6) {
        let digit = |place: u32| index / STEPS.len().pow(place) % STEPS.len();
        let target = TargetPoint::new(
            STEPS[digit(5)],
            STEPS[digit(4)],
            STEPS[digit(3)],
            STEPS[digit(2)],
            DEPTHS[digit(1)],
            STEPS[digit(0)],
        );
        digest ^= u64::from(table.biome_at(target));
        digest = digest.wrapping_mul(0x0000_0100_0000_01b3);
    }
    assert_eq!(digest, 15_074_558_872_385_058_528);
}

fn a_column_carries_its_cave_biome_under_its_surface_biome(
    router: &mcrs_minecraft_worldgen_density_router::NoiseRouter,
    table: &MultiNoiseBiomeTable,
    ids: &HashMap<String, u8>,
) -> Checked {
    let sections = y_sections();

    let palettes = multi_noise_palettes(
        router,
        table,
        None,
        ColumnPos::new(0, 0),
        &sections,
        &mut FiddleCache::default(),
        &mut BiomeBuffers::default(),
    )?;
    let grid = multi_noise_grid(
        router,
        table,
        None,
        ColumnPos::new(0, 0),
        &sections,
        &mut BiomeBuffers::default(),
    )?;
    let first = *sections.first().or_fault("the column has sections")?;
    let column: Vec<u8> = sections
        .iter()
        .map(|&section_y| grid.get(1, (section_y - first) * 4, 1))
        .collect();
    let distinct: std::collections::BTreeSet<u8> = column.iter().copied().collect();
    let mut stored = std::collections::BTreeSet::new();
    for palette in &palettes {
        palette.for_each_distinct(|biome| {
            stored.insert(biome);
        });
    }

    let name_of = |biome: &str| ids.get(biome).copied().or_fault("the preset names it");
    let forest = name_of("minecraft:forest")?;
    let dripstone_caves = name_of("minecraft:dripstone_caves")?;
    assert_eq!(
        distinct,
        [forest, dripstone_caves]
            .into_iter()
            .collect::<std::collections::BTreeSet<u8>>(),
        "the column should hold a surface biome over a cave biome"
    );
    assert!(
        stored.contains(&forest) && stored.contains(&dripstone_caves),
        "the stored column should hold both: {stored:?}"
    );
    Ok(())
}

#[test]
fn a_biome_whose_id_does_not_fit_a_byte_refuses_the_table() {
    let mut names: Vec<String> = (0..256).map(|id| format!("a:filler_{id:03}")).collect();
    names.extend(preset_ids().into_keys());
    names.sort_unstable();
    let registry = NameList(names);

    let error = MultiNoiseBiomeTable::of_preset(Preset::Overworld, &registry)
        .err()
        .expect("every preset biome sorts past the 256 fillers");
    assert!(matches!(error, BiomeTableError::Narrow(_)), "{error}");
}

#[test]
fn a_fixed_or_beta_biome_beyond_the_narrow_width_is_refused_once() {
    use mcrs_minecraft_biome::source::{BiomeSource, build_beta_lookup_table};
    use mcrs_minecraft_worldgen_seed_map::ColumnBiomes;

    let (first, last) = (Id::checked(0, 257).unwrap(), Id::checked(256, 257).unwrap());
    let beta = |stray| BiomeSource::Beta {
        land_biomes: std::array::from_fn(|i| if i == 10 { stray } else { first }),
        lookup: Arc::new(build_beta_lookup_table()),
    };

    let end = mcrs_minecraft_worldgen_seed_map::EndBiomes::from_lookup(|key| {
        mcrs_minecraft_registries::Resolver::id(
            mcrs_minecraft_registry_fixtures::test_registries(),
            &key.into(),
        )
        .ok()
    })
    .unwrap();
    let sampler = |source: &BiomeSource| {
        ColumnBiomes::new(
            source,
            |_| {
                Err(mcrs_minecraft_worldgen_seed_map::BiomeTableError::NoTable(
                    "the test gives no climate table".to_owned(),
                ))
            },
            end,
        )
    };
    for source in [BiomeSource::Fixed { biome: last }, beta(last)] {
        assert!(sampler(&source).is_err(), "{source:?}");
    }
    assert!(matches!(
        sampler(&BiomeSource::Fixed { biome: first }),
        Ok(ColumnBiomes::Fixed(0))
    ));
    assert!(matches!(sampler(&beta(first)), Ok(ColumnBiomes::Beta(_))));
}

#[test]
fn table_of_picks_the_named_or_inline_table() {
    use mcrs_minecraft_biome::climate::ParameterRange;

    let tables = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::preset_tables();
    let overworld = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_list_id(
        "minecraft:overworld",
    );
    let named = MultiNoiseBiomeSource::Preset(overworld);
    let picked = tables.table_of(&named).expect("a held list has a table");
    assert!(Arc::ptr_eq(
        &picked,
        tables.get(overworld).expect("the overworld list is held")
    ));

    let at = |value: f64, name: &str| {
        let parameters = ClimateParameters {
            temperature: ParameterRange::Point(value),
            humidity: ParameterRange::Point(0.0),
            continentalness: ParameterRange::Point(0.0),
            erosion: ParameterRange::Point(0.0),
            depth: ParameterRange::Point(0.0),
            weirdness: ParameterRange::Point(0.0),
            offset: 0.0,
        };
        MultiNoiseBiomeEntry {
            parameters,
            biome: mcrs_minecraft_registry_fixtures::biome_id(
                mcrs_minecraft_registry_fixtures::test_registries(),
                name,
            )
            .unwrap(),
        }
    };
    let inline = MultiNoiseBiomeSource::Biomes(vec![
        at(-1.0, "minecraft:plains"),
        at(0.0, "minecraft:desert"),
        at(1.0, "minecraft:swamp"),
    ]);
    assert_eq!(tables.table_of(&inline).expect("an inline list").len(), 3);
}

#[test]
fn the_shipped_parameter_lists_resolve_into_preset_tables() {
    let tables = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::preset_tables();
    let lists = mcrs_minecraft_registry_fixtures::test_registries()
        .registry::<MultiNoiseBiomeSourceParameterList>()
        .expect("the loaded registries hold the parameter lists");
    assert!(!lists.is_empty());
    for (id, name, list) in lists.iter() {
        let id = Id::checked(id.number(), lists.len()).expect("an id of the registry");
        let table = tables.get(id).expect("every list has a resolved table");
        assert_eq!(table.len(), list.preset.parameter_list().len(), "{name}");
    }
}

#[test]
fn entries_naming_one_preset_share_one_table() {
    let pair = ["test:one", "test:two"].map(|name| ResourceLocationBuf::read(name).unwrap());
    let mut diagnostics = Diagnostics::default();
    let shared = PresetBiomeTables::build(
        pair.iter().map(|name| (name, Preset::Overworld)),
        mcrs_minecraft_registry_fixtures::corpus_biomes().unwrap(),
        &mut diagnostics,
    )
    .unwrap_or_else(|| panic!("{diagnostics}"));
    let (one, two) = (Id::checked(0, 2).unwrap(), Id::checked(1, 2).unwrap());
    assert!(Arc::ptr_eq(
        shared.get(one).unwrap(),
        shared.get(two).unwrap()
    ));
}

#[test]
fn a_preset_naming_a_missing_biome_fails_the_load() {
    use mcrs_minecraft_biome::overworld_preset::nether_parameter_list;

    let missing = overworld_parameter_list()
        .value(0)
        .expect("the overworld preset has entries")
        .to_string();
    let named: BTreeSet<String> = overworld_parameter_list()
        .values()
        .chain(nether_parameter_list().values())
        .map(ToString::to_string)
        .filter(|biome| *biome != missing)
        .collect();
    let biomes = NameList::of(named.iter().map(String::as_str));
    let name = ResourceLocationBuf::read("minecraft:overworld").expect("a vanilla name");

    let mut diagnostics = Diagnostics::default();
    let built = PresetBiomeTables::build([(&name, Preset::Overworld)], &biomes, &mut diagnostics);
    assert!(built.is_none());
    let text = diagnostics.to_string();
    let line = text
        .lines()
        .find(|line| line.contains("overworld") && line.contains(missing.as_str()))
        .unwrap_or_else(|| panic!("no line names the parameter list and {missing}: {text}"));
    assert!(
        line.contains("minecraft:worldgen/multi_noise_biome_source_parameter_list"),
        "{line}"
    );
}

#[test]
fn a_parameter_list_the_loader_does_not_hold_is_not_resolved() {
    let held = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::parameter_lists().len();
    let source = MultiNoiseBiomeSource::Preset(
        Id::checked(u16::try_from(held).unwrap(), held + 1).expect("an id past the held lists"),
    );
    assert!(matches!(
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::preset_tables()
            .table_of(&source),
        Err(BiomeTableError::NoTable(_))
    ));
}

#[test]
fn the_grid_rings_the_column_by_one_quart_cell() -> Checked {
    let router = build_settings_router("overworld", 2).unwrap().router;
    let ids = preset_ids();
    let table = MultiNoiseBiomeTable::of_preset(
        Preset::Overworld,
        biomes_of(&registry_numbered_as(&ids).unwrap()).unwrap(),
    )
    .expect("the overworld preset resolves");
    a_column_carries_its_cave_biome_under_its_surface_biome(&router, &table, &ids)?;
    let sections = y_sections();
    let (chunk_x, chunk_z) = (26, 90);
    let first = sections[0];

    let palettes = multi_noise_palettes(
        &router,
        &table,
        None,
        ColumnPos::new(chunk_x, chunk_z),
        &sections,
        &mut FiddleCache::default(),
        &mut BiomeBuffers::default(),
    )?;
    let grid = multi_noise_grid(
        &router,
        &table,
        None,
        ColumnPos::new(chunk_x, chunk_z),
        &sections,
        &mut BiomeBuffers::default(),
    )
    .expect("the multi-noise path builds a grid");
    assert_eq!(
        grid.volume.size(),
        IVec3::new(6, sections.len() as i32 * 4, 6)
    );
    assert_eq!(
        grid.volume.min_block(),
        IVec3::new(chunk_x * 16 - 4, first * 16, chunk_z * 16 - 4)
    );
    assert!(
        palettes.iter().any(|palette| {
            let mut distinct = 0;
            palette.for_each_distinct(|_| distinct += 1);
            distinct > 1
        }),
        "a column with a section of several biomes"
    );

    let zoom_seed = obfuscate_seed(router.world_seed as i64);
    let min = grid.volume.min_block();
    let origin = IVec3::new(min.x >> 2, min.y >> 2, min.z >> 2);
    let (first_row, last_row) = (first * 4, sections[sections.len() - 1] * 4 + 3);
    let plain_pick = |block: BlockPos| {
        let quart = quart_cell(zoom_seed, block);
        let row = quart.y.clamp(first_row, last_row) - origin.y;
        grid.get(quart.x - origin.x, row, quart.z - origin.z)
    };
    for (index, &section_y) in sections.iter().enumerate() {
        for y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    let block = BlockPos::new(
                        chunk_x * 16 + x as i32,
                        section_y * 16 + y as i32,
                        chunk_z * 16 + z as i32,
                    );
                    assert_eq!(
                        palettes[index].get_cell(x, y, z).unwrap(),
                        plain_pick(block),
                        "block {x},{y},{z} of section {section_y}"
                    );
                }
            }
        }
    }

    let mut ws = Workspace::new();
    for (gx, gy, gz) in [(0, 0, 0), (5, grid.volume.size().y - 1, 5), (2, 7, 5)] {
        let target = climate_target_at(
            &router,
            &mut ws,
            grid.volume.block_x(gx) >> 2,
            grid.volume.block_y(gy) >> 2,
            grid.volume.block_z(gz) >> 2,
        );
        assert_eq!(
            grid.get(gx, gy, gz),
            table.biome_at(target),
            "grid cell {gx},{gy},{gz}"
        );
    }
    Ok(())
}

fn column_quarts_sampled_alone(
    router: &mcrs_minecraft_worldgen_density_router::NoiseRouter,
    table: &MultiNoiseBiomeTable,
    col: ColumnPos,
    sections: &[i32],
) -> Checked<(SampleGrid, Vec<u8>)> {
    let (&first, &last) = sections
        .first()
        .zip(sections.last())
        .or_fault("the column has sections")?;
    let height = (last - first + 1) * 4;
    let volume = SampleGrid::new(
        IVec3::new(6, height, 6),
        IVec3::new(col.x * 16 - 4, first * 16, col.z * 16 - 4),
        GridStep::of(IVec3::splat(4)).or_fault("the step is positive")?,
    );
    let roots = [TEMPERATURE, VEGETATION, CONTINENTS, EROSION, DEPTH, RIDGES];
    let points = volume.len();
    let mut values = vec![0.0f32; roots.len() * points];
    router.fill_roots(&mut Workspace::new(), &volume, &roots, &mut values);
    let mut cursor = table.cursor();
    let ids: Checked<Vec<u8>> = (0..points)
        .map(|at| {
            let root = |k: usize| {
                values
                    .get(k * points + at)
                    .copied()
                    .or_fault("the root values hold the point")
            };
            let target =
                TargetPoint::new(root(0)?, root(1)?, root(2)?, root(3)?, root(4)?, root(5)?);
            Ok(*cursor.find_value(target))
        })
        .collect();
    Ok((volume, ids?))
}

#[test]
fn a_fill_group_lends_each_column_the_quarts_it_samples_alone() -> Checked {
    let ids = preset_ids();
    let table = MultiNoiseBiomeTable::of_preset(
        Preset::Overworld,
        biomes_of(&registry_numbered_as(&ids).unwrap()).unwrap(),
    )
    .expect("the overworld preset resolves");
    let sections = y_sections();
    let full: Vec<ColumnPos> = (0..16)
        .map(|at| ColumnPos::new(-8 + at / 4, 4 + at % 4))
        .collect();
    let partial = [
        ColumnPos::new(13, -3),
        ColumnPos::new(14, -3),
        ColumnPos::new(12, -1),
        ColumnPos::new(15, -4),
    ];
    for seed in [2, 845] {
        let router = build_settings_router("overworld", seed).unwrap().router;
        for group in [&full[..], &partial[..]] {
            let climate = ClimateBox::sample(
                &router,
                &table,
                group.iter().copied(),
                &sections,
                &mut BiomeBuffers::default(),
            )
            .unwrap();
            for &col in group {
                let grid = BiomeGrid::from_window(climate.window(col).unwrap());
                let (volume, ids) = column_quarts_sampled_alone(&router, &table, col, &sections)?;
                assert_eq!(grid.volume, volume, "seed {seed} column {col:?}");
                assert!(
                    grid.ids == ids,
                    "seed {seed} column {col:?} reads other quarts"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_climate_box_beyond_its_budget_or_the_coordinate_range_is_declined() {
    let ids = preset_ids();
    let table = MultiNoiseBiomeTable::of_preset(
        Preset::Overworld,
        biomes_of(&registry_numbered_as(&ids).unwrap()).unwrap(),
    )
    .expect("the overworld preset resolves");
    let router = build_settings_router("overworld", 0).unwrap().router;
    let sections = y_sections();
    for (columns, refused) in [
        (
            [ColumnPos::new(0, 0), ColumnPos::new(256, 256)],
            ClimateSampleError::TooManyColumns,
        ),
        (
            [ColumnPos::new(i32::MAX, 0), ColumnPos::new(i32::MAX, 1)],
            ClimateSampleError::OutOfRange,
        ),
        (
            [ColumnPos::new(i32::MIN, 0), ColumnPos::new(i32::MAX, 0)],
            ClimateSampleError::OutOfRange,
        ),
    ] {
        let sampled = ClimateBox::sample(
            &router,
            &table,
            columns,
            &sections,
            &mut BiomeBuffers::default(),
        );
        assert!(
            matches!(sampled, Err(error) if error == refused),
            "{columns:?}"
        );
    }
}

#[test]
fn a_column_that_cannot_be_sampled_reports_its_cause_instead_of_no_sections() {
    let ids = preset_ids();
    let table = MultiNoiseBiomeTable::of_preset(
        Preset::Overworld,
        biomes_of(&registry_numbered_as(&ids).unwrap()).unwrap(),
    )
    .expect("the overworld preset resolves");
    let biomes = ColumnBiomes::MultiNoise(Arc::new(table));
    let router = build_settings_router("overworld", 0).unwrap().router;
    let sections = y_sections();
    for (col, y_sections, refused) in [
        (
            ColumnPos::new(0, 0),
            &[][..],
            ClimateSampleError::NoSections,
        ),
        (
            ColumnPos::new(i32::MAX, 0),
            &sections[..],
            ClimateSampleError::OutOfRange,
        ),
    ] {
        let palettes = column_biome_palettes(
            &router,
            &biomes,
            None,
            col,
            y_sections,
            &mut FiddleCache::default(),
            &mut BiomeBuffers::default(),
        );
        assert!(
            matches!(palettes, Err(error) if error == refused),
            "{col:?} {}",
            y_sections.len()
        );
    }
}

#[test]
fn a_climate_tie_resolves_in_a_fill_group_as_in_the_column_alone() {
    use mcrs_minecraft_biome::climate::ParameterRange;
    use mcrs_minecraft_worldgen_density_function::DensityFunctionHolder;
    use mcrs_minecraft_worldgen_density_function::{NoiseGeneratorSettings, RouterFunctions};
    use mcrs_minecraft_worldgen_density_router::RouterBuild;

    let at = |temperature: f64| ClimateParameters {
        temperature: ParameterRange::Point(temperature),
        humidity: ParameterRange::Point(0.0),
        continentalness: ParameterRange::Point(0.0),
        erosion: ParameterRange::Point(0.0),
        depth: ParameterRange::Point(0.0),
        weirdness: ParameterRange::Point(0.0),
        offset: 0.0,
    };
    let registry = mcrs_minecraft_registry_fixtures::biome_registry(&[
        "minecraft:snowy_plains",
        "minecraft:desert",
    ])
    .unwrap();
    let cold =
        mcrs_minecraft_registry_fixtures::biome_id(&registry, "minecraft:snowy_plains").unwrap();
    let hot = mcrs_minecraft_registry_fixtures::biome_id(&registry, "minecraft:desert").unwrap();
    let table = MultiNoiseBiomeTable::from_entries(&[
        MultiNoiseBiomeEntry {
            parameters: at(-0.5),
            biome: cold,
        },
        MultiNoiseBiomeEntry {
            parameters: at(0.5001),
            biome: hot,
        },
    ])
    .expect("an explicit list resolves");
    let tie = TargetPoint::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let warm = if cold.narrow::<u8>().ok() == Some(table.biome_at(tie)) {
        0.5
    } else {
        -0.5
    };

    let mut settings: NoiseGeneratorSettings = mcrs_minecraft_worldgen_fixtures::read(
        "noise_settings",
        &ResourceLocationBuf::minecraft("overworld").unwrap(),
    );
    settings.noise_router = RouterFunctions {
        temperature: DensityFunctionHolder::y_gradient(-64, 0, 0.0, warm),
        ..RouterFunctions::of_density(DensityFunctionHolder::ZERO)
    };
    let router = mcrs_minecraft_worldgen_density_router::RouterBuilder::new(
        &settings,
        &mcrs_minecraft_worldgen_fixtures::registry("density_function"),
        &mcrs_minecraft_worldgen_fixtures::registry("noise"),
        0,
        RouterBuild::default(),
    )
    .and_then(|builder| {
        builder.build(
            mcrs_minecraft_worldgen_corpus_fixtures::support::router_blocks(
                mcrs_minecraft_registry_fixtures::corpus(),
            )
            .unwrap(),
        )
    })
    .unwrap()
    .router;
    let sections: Vec<i32> = (-4..20).collect();
    let left = ColumnPos::new(0, 0);
    let right = ColumnPos::new(1, 0);
    let group = ClimateBox::sample(
        &router,
        &table,
        [left, right],
        &sections,
        &mut BiomeBuffers::default(),
    )
    .unwrap();
    let alone = ClimateBox::sample(
        &router,
        &table,
        [right],
        &sections,
        &mut BiomeBuffers::default(),
    )
    .unwrap();
    assert!(
        BiomeGrid::from_window(group.window(right).unwrap()).ids
            == BiomeGrid::from_window(alone.window(right).unwrap()).ids,
        "the right column reads a tie through the history of the left one"
    );
}
