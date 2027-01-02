use crate::beard::{BeardifierPlacement, beardifier_placement};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::block_state::BlockState;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_noise::proto::NoiseParam;
use mcrs_minecraft_registries::{IdSet, KeySet, Registries};
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Resolve;
use mcrs_minecraft_worldgen_density_function::DensityFunctionHolder;
use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;
use mcrs_minecraft_worldgen_density_router::CompileError;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_density_router::RouterBlocks;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_surface::compile::{MaterialProgram, build_router_and_material};
use mcrs_minecraft_worldgen_surface::{
    MaterialConditionHolder, MaterialInputs, MaterialRuleHolder,
};
use std::collections::BTreeMap;

fn named<T: RegistryValue + Clone + Send + Sync + 'static>(
    registries: &Registries,
) -> BTreeMap<ResourceLocationBuf, T> {
    registries
        .registry::<T>()
        .into_iter()
        .flat_map(mcrs_minecraft_registries::Registry::iter)
        .map(|(_, name, value)| (name.clone(), value.clone()))
        .collect()
}

fn density_functions(
    registries: &Registries,
) -> BTreeMap<ResourceLocationBuf, DensityFunctionHolder> {
    named(registries)
}

pub fn build_dimension_router(
    registries: &Registries,
    settings: &NoiseGeneratorSettings,
    seed: u64,
    build: RouterBuild,
    block: &impl Fn(&BlockState) -> Option<VoxelId>,
) -> Result<(NoiseTerrain, MaterialProgram), CompileError> {
    let resolve = |state: &BlockState| {
        block(state).ok_or_else(|| CompileError::UnknownBlockState(state.name.as_str().to_string()))
    };
    let stone = BlockState::from(Block::Stone);
    let blocks = RouterBlocks {
        default_block: resolve(settings.default_block.as_ref().unwrap_or(&stone))?,
        default_fluid: resolve(&settings.default_fluid)?,
        water: resolve(&Block::Water.into())?,
        lava: resolve(&Block::Lava.into())?,
    };

    let rules = named::<MaterialRuleHolder>(registries);
    let conditions = named::<MaterialConditionHolder>(registries);
    let biome_tags = registries.tags::<Biome>();
    let biomes = |set: &KeySet<Biome>| {
        let set = IdSet::<Biome>::resolve(set.clone(), registries).ok()?;
        Some(
            set.ids(biome_tags.as_ref()?)
                .map(mcrs_minecraft_resource_id::Id::number)
                .collect(),
        )
    };
    let material = MaterialInputs {
        rules: &rules,
        conditions: &conditions,
        block,
        biomes: &biomes,
    };
    build_router_and_material(
        settings,
        &density_functions(registries),
        &named::<NoiseParam>(registries),
        seed,
        build,
        blocks,
        &material,
    )
}

pub fn dimension_beardifier_placement(
    registries: &Registries,
    settings: &NoiseGeneratorSettings,
) -> BeardifierPlacement {
    beardifier_placement(
        &settings.noise_router.final_density,
        &density_functions(registries),
    )
}
