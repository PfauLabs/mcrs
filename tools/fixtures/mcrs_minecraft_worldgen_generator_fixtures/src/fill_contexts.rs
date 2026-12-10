use crate::support::block_tags;
use crate::support::blocks;
use crate::support::registries_over;
use crate::support::test_registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use std::sync::{Arc, LazyLock};

use mcrs_minecraft_chunk::palette::{BiomePalette, BlockPalette};
use mcrs_minecraft_chunk::{ColumnHeights, VoxelId};
use mcrs_minecraft_registries::Registries;
use mcrs_voxel::ColumnPos;

use mcrs_minecraft_worldgen_generator::staging::{
    FilledSnapshot, RegionSnapshots, TerrainHeightmaps, region_column,
};
use mcrs_minecraft_worldgen_generator::task::ColumnSource;

pub fn surface_ids_over(
    registries: &Registries,
) -> std::sync::Arc<mcrs_minecraft_worldgen_generator::SurfaceIds> {
    let mut diagnostics = mcrs_minecraft_registries::Diagnostics::default();
    let ids = mcrs_minecraft_worldgen_generator::SurfaceIds::resolve(registries, &mut diagnostics)
        .unwrap_or_else(|| panic!("the registries hold the surface biomes: {diagnostics}"));
    std::sync::Arc::new(ids)
}

pub fn bare_fill_context(
    terrain: impl Into<std::sync::Arc<mcrs_minecraft_worldgen_density_router::NoiseTerrain>>,
) -> mcrs_minecraft_worldgen_generator::stages::FillContext {
    fill_context_with(terrain, None)
}

pub fn fill_context_with(
    terrain: impl Into<std::sync::Arc<mcrs_minecraft_worldgen_density_router::NoiseTerrain>>,
    features: Option<
        std::sync::Arc<mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram>,
    >,
) -> mcrs_minecraft_worldgen_generator::stages::FillContext {
    let terrain = terrain.into();
    mcrs_minecraft_worldgen_generator::stages::FillContext {
        world: features.as_ref().map(|_| Arc::clone(world_states())),
        y_sections: mcrs_minecraft_worldgen_generator::stages::dimension_y_sections(
            &terrain.router,
            -64,
            24,
        ),
        terrain: Some(terrain),
        material: None,
        blocks: blocks().0.clone(),
        biome: None,
        predicates: mcrs_minecraft_heightmap::heightmap_predicates(blocks(), block_tags()),
        program: modern_program(features),
        structures: None,
    }
}

pub fn modern_program(
    features: Option<Arc<mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram>>,
) -> mcrs_minecraft_worldgen_generator::stages::ColumnProgram {
    mcrs_minecraft_worldgen_generator::stages::ColumnProgram {
        generator: mcrs_minecraft_worldgen_generator::stages::ColumnGenerator::Modern {
            surface: None,
            carver_blocks: Arc::new(
                mcrs_minecraft_worldgen_generator::modern_carvers::ModernCarverBlockIds::resolve(
                    &blocks().0,
                    [],
                ),
            ),
        },
        biomes: mcrs_minecraft_worldgen_generator::ColumnBiomes::None,
        carvers: None,
        features,
    }
}

pub fn biome_registry(names: &[&str]) -> Registries {
    let mut names = names.to_vec();
    names.sort_unstable();
    registries_over(&names)
}

pub fn parameter_lists() -> &'static mcrs_minecraft_biome::parameter_list::ParameterLists {
    static LISTS: std::sync::OnceLock<mcrs_minecraft_biome::parameter_list::ParameterLists> =
        std::sync::OnceLock::new();
    LISTS.get_or_init(|| {
        mcrs_minecraft_biome::parameter_list::parameter_lists_of(test_registries())
            .expect("the loaded registries hold the parameter lists")
    })
}

pub fn preset_tables()
-> &'static mcrs_minecraft_worldgen_generator::preset_biome_tables::PresetBiomeTables {
    static TABLES: LazyLock<
        mcrs_minecraft_worldgen_generator::preset_biome_tables::PresetBiomeTables,
    > = LazyLock::new(|| {
        let mut diagnostics = mcrs_minecraft_registries::Diagnostics::default();
        mcrs_minecraft_worldgen_generator::preset_biome_tables::PresetBiomeTables::resolve(
            test_registries(),
            &mut diagnostics,
        )
        .unwrap_or_else(|| panic!("the corpus holds every preset biome: {diagnostics}"))
    });
    &TABLES
}

pub fn parameter_list_id(
    name: impl std::fmt::Display,
) -> mcrs_minecraft_resource_id::Id<
    mcrs_minecraft_worldgen_key::registry_keys::MultiNoiseBiomeSourceParameterList,
> {
    let name = name.to_string();
    let key = ResourceKeyBuf::from_location(
        ResourceLocationBuf::read(&name).unwrap_or_else(|e| panic!("{name}: {e}")),
    );
    mcrs_minecraft_registries::Resolver::id(test_registries(), &key)
        .unwrap_or_else(|e| panic!("{e}"))
}

pub fn flat_snapshot(
    col: ColumnPos,
    y_sections: &Arc<[i32]>,
    section_block: impl Fn(i32) -> Option<VoxelId>,
    top: Option<i32>,
) -> FilledSnapshot {
    let terrain = top.map(|top| {
        let mut heights = ColumnHeights::new(y_sections.len() as u32 * 16, y_sections[0] * 16);
        for x in 0..16 {
            for z in 0..16 {
                heights.set(x, z, top);
            }
        }
        TerrainHeightmaps::new(heights.clone(), heights)
    });
    FilledSnapshot {
        col,
        y_sections: y_sections.clone(),
        sections: y_sections
            .iter()
            .map(|&section_y| {
                let block = section_block(section_y)?;
                Some((
                    BlockPalette::homogeneous(block),
                    BiomePalette::homogeneous(0),
                ))
            })
            .collect(),
        terrain,
        maps: None,
        source: ColumnSource::Generated,
        block_entities: Vec::new(),
        entities: Vec::new(),
        ticks: Vec::new(),
    }
}

pub fn region_of(
    center: ColumnPos,
    snapshot: impl Fn(ColumnPos) -> FilledSnapshot,
) -> RegionSnapshots {
    std::array::from_fn(|slot| Arc::new(snapshot(region_column(center, slot))))
}

pub fn beta_carver_table(
    source: &mcrs_minecraft_biome::source::BiomeSource,
) -> mcrs_minecraft_worldgen_generator::modern_carvers::CarverBiomeTable {
    mcrs_minecraft_worldgen_generator::modern_carvers::CarverBiomeTable::beta(source, |_| {
        Arc::from([mcrs_minecraft_worldgen_carver::config::CarverConfig::BetaCave])
    })
    .expect("a Beta biome source")
}

pub fn preset_ids() -> std::collections::HashMap<String, u8> {
    let mut ids = std::collections::HashMap::new();
    for biome in mcrs_minecraft_biome::overworld_preset::overworld_parameter_list().values() {
        let next = ids.len() as u8;
        ids.entry(biome.to_string()).or_insert(next);
    }
    ids
}

pub fn registry_numbered_as(ids: &std::collections::HashMap<String, u8>) -> Registries {
    let mut named: Vec<(&u8, &String)> = ids.iter().map(|(name, id)| (id, name)).collect();
    named.sort();
    let names: Vec<&str> = named.into_iter().map(|(_, name)| name.as_str()).collect();
    crate::support::registries_over(&names)
}

pub fn world_states() -> &'static Arc<mcrs_minecraft_worldgen_feature::placer::WorldStates> {
    static STATES: LazyLock<Arc<mcrs_minecraft_worldgen_feature::placer::WorldStates>> =
        LazyLock::new(|| {
            let registries = biome_registry(&["minecraft:plains"]);
            let states =
                mcrs_minecraft_worldgen_generator::resolver::world_states(&blocks().0, &registries)
                    .expect("the world states resolve");
            Arc::new(states)
        });
    &STATES
}
