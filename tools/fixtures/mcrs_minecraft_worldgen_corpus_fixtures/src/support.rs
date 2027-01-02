use std::sync::Arc;

use anyhow::Context as _;

use mcrs_minecraft_block::definition::BlockDefinitions;

use mcrs_minecraft_registries::{IdSet, KeySet, Registries};
use mcrs_minecraft_resource_id::Resolve;

use mcrs_minecraft_registry_fixtures::{biome_id, corpus, corpus_biomes, test_registries};

use mcrs_minecraft_resource::ResourceLocationBuf;

use mcrs_minecraft_worldgen_fixtures::registry;

use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;

use mcrs_minecraft_worldgen_density_router::NoiseTerrain;

use mcrs_minecraft_worldgen_density_router::RouterBlocks;

use mcrs_minecraft_worldgen_density_router::RouterBuild;

use mcrs_minecraft_worldgen_density_router::RouterBuilder;

use mcrs_minecraft_worldgen_key::registry_keys::Biome;

pub fn router_blocks(blocks: &BlockDefinitions) -> Option<RouterBlocks> {
    Some(RouterBlocks {
        default_block: blocks.default_state("minecraft:stone")?.number().into(),
        default_fluid: blocks.default_state("minecraft:water")?.number().into(),
        water: blocks.default_state("minecraft:water")?.number().into(),
        lava: blocks.default_state("minecraft:lava")?.number().into(),
    })
}

pub fn build_settings_router(settings_name: &str, seed: u64) -> anyhow::Result<NoiseTerrain> {
    let blocks = router_blocks(corpus()).context("the corpus holds the router blocks")?;
    let settings: NoiseGeneratorSettings = mcrs_minecraft_worldgen_fixtures::read(
        "noise_settings",
        &settings_location(settings_name)?,
    );
    RouterBuilder::new(
        &settings,
        &registry("density_function"),
        &registry("noise"),
        seed,
        RouterBuild::default(),
    )
    .and_then(|builder| builder.build(blocks))
    .map_err(|e| anyhow::anyhow!("{settings_name}: {e}"))
}

fn settings_location(settings_name: &str) -> anyhow::Result<ResourceLocationBuf> {
    ResourceLocationBuf::minecraft(settings_name)
        .map_err(|e| anyhow::anyhow!("{settings_name}: {e}"))
}

pub fn build_beta_router() -> anyhow::Result<NoiseTerrain> {
    build_settings_router("beta", 12345)
}

pub fn material_router(
    settings_name: &str,
    seed: u64,
    registries: &Registries,
) -> anyhow::Result<(
    NoiseTerrain,
    mcrs_minecraft_worldgen_surface::compile::MaterialProgram,
)> {
    use mcrs_minecraft_worldgen_surface::MaterialInputs;
    use mcrs_minecraft_worldgen_surface::compile::build_router_and_material;

    let blocks = router_blocks(corpus()).context("the corpus holds the router blocks")?;
    let settings: NoiseGeneratorSettings = mcrs_minecraft_worldgen_fixtures::read(
        "noise_settings",
        &settings_location(settings_name)?,
    );
    let biomes = material_biomes(registries);
    let inputs = MaterialInputs {
        rules: &registry("material_rule"),
        conditions: &registry("material_condition"),
        block: &|state| {
            corpus()
                .block(state.name.as_str())
                .map(|block| block.default_state_id.number().into())
        },
        biomes: &biomes,
    };
    build_router_and_material(
        &settings,
        &registry("density_function"),
        &registry("noise"),
        seed,
        RouterBuild::default(),
        blocks,
        &inputs,
    )
    .map_err(|e| anyhow::anyhow!("{settings_name}: {e}"))
}

pub fn material_biomes(
    registries: &Registries,
) -> impl Fn(&KeySet<Biome>) -> Option<Vec<u16>> + '_ {
    let tags = registries.tags::<Biome>();
    move |set: &KeySet<Biome>| {
        let set = IdSet::<Biome>::resolve(set.clone(), registries).ok()?;
        Some(
            set.ids(tags.as_ref()?)
                .map(mcrs_minecraft_resource_id::Id::number)
                .collect(),
        )
    }
}

pub fn carvers_of(
    biome: mcrs_minecraft_resource::ResourceLocation<'_>,
) -> anyhow::Result<Arc<[mcrs_minecraft_worldgen_carver::config::CarverConfig]>> {
    let id = biome_id(test_registries(), &biome.to_string())?;
    carver_list(id.index()).with_context(|| format!("the carvers of {biome}"))
}

pub fn carver_list(
    biome: usize,
) -> Option<Arc<[mcrs_minecraft_worldgen_carver::config::CarverConfig]>> {
    let registries = test_registries();
    let configs = registries.registry::<mcrs_minecraft_worldgen_carver::config::CarverConfig>()?;
    let tags = registries.tags::<mcrs_minecraft_biome_file::Carvers>()?;
    let (_, _, biome) = corpus_biomes()?.iter().nth(biome)?;
    biome
        .carvers
        .ids(&tags)
        .map(|id| configs.get(id).cloned())
        .collect()
}
