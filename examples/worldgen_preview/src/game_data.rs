use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::{self, Blocks, CORPUS_DIRECTORY};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_datapack::{
    DirectoryPacks, Level, PackContent, PackFiles, PackSource, PackStack, REPOSITORY_PACKS,
    RootPacks,
};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_game_registries::registries::declarations;
use mcrs_minecraft_game_registries::registries::{DATAPACK_REPORT, REGISTRY_REPORT, Reports};
use mcrs_minecraft_heightmap::heightmap_predicates;
use mcrs_minecraft_registries::{Registries, RegistriesBuilder};
use mcrs_minecraft_registry_load::{Loaded, RegistryAdditions, load_packs};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::{Dimensions, bake};
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use mcrs_minecraft_world_preset::world_preset_keys::NORMAL;
use mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_feature::template::decode_template;
use mcrs_minecraft_worldgen_generator::stages::{DimensionWorldgen, FeatureDecoration};
use mcrs_minecraft_worldgen_generator::structures::Templates;
use mcrs_minecraft_worldgen_generator::world_tables::{
    DimensionInputs, StructureSource, WorldTables, freeze_dimension_structures,
};
use mcrs_minecraft_worldgen_seed_map::StructureIndex;
use mcrs_minecraft_worldgen_terrain::{TerrainContext, TerrainInputs, TerrainTables};

use crate::arguments::Arguments;

pub struct GameData {
    pub blocks: Blocks,
    pub biome_names: Vec<ResourceLocationBuf>,
    pub min_y: i32,
    pub height: u32,
    pub terrain: TerrainContext,
    pub structures: Arc<StructureIndex>,
    pub decoration: FeatureDecoration,
}

impl GameData {
    pub fn load(arguments: &Arguments) -> anyhow::Result<Self> {
        let mut packs = DirectoryPacks::new(arguments.assets.clone(), arguments.vanilla.clone());
        for pack in &arguments.packs {
            packs = packs.with_pack(pack)?;
        }
        let (registries, stack) = load_registries(&packs)?;
        let blocks = Blocks(Arc::new(block_definitions(&arguments.assets)?));
        let tags = registries
            .tags::<Block>()
            .context("the registries hold no block tags")?;
        let entry = bake(preset_dimensions(&registries)?, &registries)
            .map_err(anyhow::Error::msg)?
            .into_iter()
            .find(|(key, _)| *key.location() == arguments.dimension)
            .map(|(_, entry)| entry)
            .with_context(|| format!("the world has no dimension {}", arguments.dimension))?;
        let terrain_tables =
            TerrainTables::build(&registries, heightmap_predicates(&blocks, &tags));
        for missing in terrain_tables.missing() {
            eprintln!("a worldgen table is missing: {missing:?}");
        }

        let dimension_type = registries
            .registry::<DimensionTypeFile>()
            .and_then(|types| types.get(entry.dimension_type))
            .context("the dimension names a dimension type the registry does not hold")?;
        let sources = match &entry.generator {
            ChunkGenerator::Noise(generator) => vec![StructureSource {
                dimension: &arguments.dimension,
                biomes: &generator.biome_source,
                structures: entry.structures,
            }],
            ChunkGenerator::Flat(_) | ChunkGenerator::Debug => Vec::new(),
        };
        let roots = RootPacks::read(&packs)?;
        let templates = |names: &BTreeSet<_>| {
            templates(&packs, &roots, &stack, names).unwrap_or_else(|error| {
                eprintln!("the structure templates cannot be read: {error:#}");
                Templates::new()
            })
        };
        let mut structures =
            freeze_dimension_structures(&registries, &blocks, &sources, &templates)?;
        let dimension = DimensionInputs {
            name: &arguments.dimension,
            generator: &entry.generator,
            structures: structures.remove(&arguments.dimension).unwrap_or_default(),
            min_y: dimension_type.min_y,
            section_count: dimension_type.height >> 4,
        };
        let tables = WorldTables::build(&registries, std::slice::from_ref(&dimension), &templates)?;
        let (support, issues) = BlockSupport::bake(&blocks, &registries);
        for issue in &issues {
            eprintln!("a block support rule does not bake: {issue}");
        }
        let inputs = TerrainInputs {
            tables: &terrain_tables,
            registries: &registries,
            blocks: &blocks,
            seed: arguments.seed,
            build: RouterBuild::default(),
        };
        let DimensionWorldgen {
            terrain,
            structures,
            decoration,
        } = DimensionWorldgen::build(&inputs, &tables, &dimension, &support)?;
        let biome_names = registries
            .registry::<BiomeFile>()
            .context("the registries hold no biomes")?
            .iter()
            .map(|(_, name, _)| name.clone())
            .collect();
        Ok(Self {
            blocks,
            biome_names,
            min_y: dimension_type.min_y,
            height: dimension_type.height,
            terrain,
            structures,
            decoration,
        })
    }
}

fn load_registries(packs: &DirectoryPacks) -> anyhow::Result<(Registries, PackStack)> {
    let mut additions = RegistryAdditions::default();
    additions
        .local_packs
        .extend(REPOSITORY_PACKS.map(str::to_owned));
    add_vanilla_worldgen(&mut additions)?;
    let extra = std::mem::take(&mut additions.declarations);
    let reports = Reports {
        datapack: &packs.read(DATAPACK_REPORT)?,
        registries: &packs.read(REGISTRY_REPORT)?,
    };
    let declarations = declarations(reports, extra)?;
    let builder =
        RegistriesBuilder::new(declarations).map_err(|error| anyhow::anyhow!("{error}"))?;
    let Loaded {
        registries,
        diagnostics,
        stack,
    } = load_packs(packs, builder, additions)?;
    for diagnostic in diagnostics.iter() {
        if diagnostic.level() != Level::Info {
            eprintln!("{diagnostic}");
        }
    }
    Ok((registries, stack))
}

fn preset_dimensions(registries: &Registries) -> anyhow::Result<&Dimensions> {
    let presets = registries
        .registry::<WorldPreset>()
        .context("the registries hold no world presets")?;
    presets
        .by_name(NORMAL.location())
        .and_then(|id| presets.get(id))
        .map(|preset| &preset.dimensions)
        .with_context(|| format!("no world preset {}", NORMAL.location()))
}

fn block_definitions(assets: &Path) -> anyhow::Result<definition::BlockDefinitions> {
    let directory = assets.join(CORPUS_DIRECTORY);
    let mut files = Vec::new();
    for entry in fs::read_dir(&directory).with_context(|| directory.display().to_string())? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let bytes = fs::read(&path).with_context(|| path.display().to_string())?;
            files.push((path.display().to_string(), bytes));
        }
    }
    files.sort();
    let names: Vec<&str> = Block::ALL
        .iter()
        .map(|block| block.as_static_str())
        .collect();
    let (definitions, _) = definition::build_block_definitions(&names, files)?;
    Ok(definitions)
}

// Each template is read from the highest pack of the stack that holds it, overlays and filters included, and a template only built into the server comes last.
fn templates(
    packs: &DirectoryPacks,
    roots: &RootPacks,
    stack: &PackStack,
    names: &BTreeSet<ResourceLocationBuf>,
) -> anyhow::Result<Templates> {
    let mut builtin = mcrs_minecraft_worldgen_builtin::templates()?;
    let relative = |name: &ResourceLocationBuf| format!("structure/{}.nbt", name.path());
    let wanted: BTreeSet<String> = names.iter().map(relative).collect();
    let mut files = PackFiles::default();
    roots.read_files(packs, stack, &mut files, ".nbt", |path| {
        wanted.contains(path)
    })?;
    let listing = stack.files(&mut files);
    let mut top: BTreeMap<(&str, &str), Cow<'_, [u8]>> = BTreeMap::new();
    for file in listing.visible {
        if let PackContent::Bytes(bytes) = file.content {
            top.insert((file.namespace, file.relative), bytes);
        }
    }
    let mut templates = Templates::new();
    for name in names {
        let template = match top.get(&(name.namespace(), relative(name).as_str())) {
            Some(bytes) => {
                decode_template(bytes).with_context(|| format!("the template {name}"))?
            }
            None => match builtin.remove(name) {
                Some(template) => template,
                None => continue,
            },
        };
        templates.insert(name.clone(), template);
    }
    Ok(templates)
}
