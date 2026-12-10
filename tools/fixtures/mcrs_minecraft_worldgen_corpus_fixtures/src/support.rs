use std::sync::OnceLock;

use anyhow::Context as _;

use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};

use mcrs_minecraft_chunk::VoxelId;

use mcrs_voxel::BlockStateId;

pub fn corpus() -> &'static BlockDefinitions {
    &blocks().0
}

pub fn corpus_state_of(voxel: VoxelId) -> Option<BlockStateId> {
    BlockStateId::checked(voxel.0, corpus().state_count())
}

pub fn blocks() -> &'static Blocks {
    &mcrs_minecraft_registry_fixtures::test_corpus().0
}

use mcrs_minecraft_worldgen_fixtures::registry;

use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;

use mcrs_minecraft_worldgen_density_router::NoiseTerrain;

use mcrs_minecraft_worldgen_density_router::RouterBlocks;

use mcrs_minecraft_worldgen_density_router::RouterBuild;

use mcrs_minecraft_worldgen_density_router::RouterBuilder;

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

use std::sync::Arc;

use mcrs_minecraft_biome::TemperatureModifier;

use mcrs_minecraft_biome_file::BiomeFile;

use mcrs_minecraft_block_key::block_keys::Block;

use mcrs_minecraft_registries::{IdSet, KeySet, Registries, Registry, Resolve, Resolver, Tags};

use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};

use mcrs_minecraft_resource_id::Id;

use mcrs_minecraft_biome::biome_climate::BiomeClimate;

use mcrs_minecraft_worldgen_key::registry_keys::Biome;

pub type Biomes = Registry<BiomeFile>;

pub fn test_registries() -> &'static Registries {
    mcrs_minecraft_registry_fixtures::test_registries()
}

pub fn biomes_of(registries: &Registries) -> Option<&Biomes> {
    registries.registry::<BiomeFile>()
}

pub fn biome_id(registries: &Registries, name: &str) -> anyhow::Result<Id<Biome>> {
    let key = ResourceKeyBuf::from_location(
        ResourceLocationBuf::read(name).map_err(|e| anyhow::anyhow!("{name}: {e}"))?,
    );
    Resolver::id(registries, &key).map_err(|e| anyhow::anyhow!("{e}"))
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

pub fn block_tags() -> Option<&'static Tags<Block>> {
    static TAGS: OnceLock<Tags<Block>> = OnceLock::new();
    if let Some(tags) = TAGS.get() {
        return Some(tags);
    }
    let tags = test_registries().tags::<Block>()?;
    Some(TAGS.get_or_init(|| tags))
}

pub fn corpus_biomes() -> Option<&'static Biomes> {
    biomes_of(test_registries())
}

pub fn corpus_climate() -> Option<&'static Arc<[BiomeClimate]>> {
    static CLIMATE: OnceLock<Arc<[BiomeClimate]>> = OnceLock::new();
    if let Some(climate) = CLIMATE.get() {
        return Some(climate);
    }
    let climate: Arc<[BiomeClimate]> = corpus_biomes()?
        .iter()
        .map(|(_, _, biome)| BiomeClimate {
            base_temperature: biome.temperature,
            frozen: biome.temperature_modifier == Some(TemperatureModifier::Frozen),
            has_precipitation: biome.has_precipitation,
        })
        .collect();
    Some(CLIMATE.get_or_init(|| climate))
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

pub fn biome_tags() -> Option<Tags<Biome>> {
    test_registries().tags::<Biome>()
}

pub fn registries_over(leading: &[&str]) -> anyhow::Result<Registries> {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use mcrs_minecraft_game_registries::packs::Reports;
    use mcrs_minecraft_registry_fixtures::{load_received, sent_by};
    use mcrs_minecraft_registry_receive::Received;

    const REPORTS: Reports<'static> = Reports {
        datapack: include_bytes!(concat!(
            env!("MCRS_WORKSPACE_ROOT"),
            "/assets/mcrs/reports/datapack.json"
        )),
        registries: include_bytes!(concat!(
            env!("MCRS_WORKSPACE_ROOT"),
            "/assets/mcrs/reports/registries.json"
        )),
    };
    static SENT: OnceLock<Received> = OnceLock::new();
    static OVER: OnceLock<Mutex<HashMap<Vec<String>, Registries>>> = OnceLock::new();

    let key: Vec<String> = leading.iter().map(|name| (*name).to_owned()).collect();
    let mut over = OVER
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(registries) = over.get(&key) {
        return Ok(registries.clone());
    }
    let mut received = SENT
        .get_or_init(|| sent_by(test_registries(), false))
        .clone();
    let biome_key = mcrs_minecraft_worldgen_key::registry_keys::BIOME
        .location()
        .to_buf();
    let (_, entries) = received
        .registries
        .iter_mut()
        .find(|(registry, _)| *registry == biome_key)
        .context("the server sends its biomes")?;
    let stand_in = entries
        .iter()
        .find(|(name, _)| name.as_str() == "minecraft:plains")
        .map(|(_, data)| data.clone())
        .context("the server sends minecraft:plains")?;
    let loaded = entries.len();
    for name in leading {
        if !entries.iter().any(|(entry, _)| entry.as_str() == *name) {
            let name =
                ResourceLocationBuf::read(name).map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
            entries.push((name, stand_in.clone()));
        }
    }
    let rank = |name: &ResourceLocationBuf| {
        leading
            .iter()
            .position(|leading| *leading == name.as_str())
            .unwrap_or(leading.len())
    };
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&index| {
        entries
            .get(index)
            .map_or(leading.len(), |(name, _)| rank(name))
    });
    let mut renumbered = vec![0; loaded];
    for (new, &old) in order.iter().enumerate() {
        if let Some(number) = renumbered.get_mut(old) {
            *number = new as i32;
        }
    }
    *entries = order
        .iter()
        .filter_map(|&index| entries.get(index).cloned())
        .collect();
    for (_, biome_tags) in received
        .tags
        .iter_mut()
        .filter(|(registry, _)| *registry == biome_key)
    {
        for (_, members) in biome_tags {
            for member in members {
                *member = *renumbered
                    .get(*member as usize)
                    .context("a biome tag names a loaded biome")?;
            }
        }
    }
    let (loaded, _) = load_received(REPORTS, &received, None)
        .map_err(|error| anyhow::anyhow!("the renumbered biomes do not load: {error}"))?;
    over.insert(key, loaded.clone());
    Ok(loaded)
}

pub fn biome_registry(names: &[&str]) -> anyhow::Result<Registries> {
    let mut names = names.to_vec();
    names.sort_unstable();
    registries_over(&names)
}

pub fn preset_ids() -> std::collections::HashMap<String, u8> {
    let mut ids = std::collections::HashMap::new();
    for biome in mcrs_minecraft_biome::overworld_preset::overworld_parameter_list().values() {
        let next = ids.len() as u8;
        ids.entry(biome.to_string()).or_insert(next);
    }
    ids
}

pub fn registry_numbered_as(
    ids: &std::collections::HashMap<String, u8>,
) -> anyhow::Result<Registries> {
    let mut named: Vec<(&u8, &String)> = ids.iter().map(|(name, id)| (id, name)).collect();
    named.sort();
    let names: Vec<&str> = named.into_iter().map(|(_, name)| name.as_str()).collect();
    registries_over(&names)
}
