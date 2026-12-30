use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::{self, Blocks, CORPUS_DIRECTORY};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_client_jar::{ClientJar, Progress, vanilla_pack};
use mcrs_minecraft_datapack::{
    DirectoryPacks, Level, PackContent, PackFiles, PackSource, PackStack, RootPacks,
};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_game_registries::registries::declarations;
use mcrs_minecraft_game_registries::registries::{DATAPACK_REPORT, REGISTRY_REPORT, Reports};
use mcrs_minecraft_heightmap::heightmap_predicates;
use mcrs_minecraft_registries::{Registries, RegistriesBuilder};
use mcrs_minecraft_registry_load::{Loaded, RegistryAdditions, load_packs};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::dimension::{DimensionEntries, bake};
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use mcrs_minecraft_world_preset::world_preset_keys::NORMAL;
use mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen;
use mcrs_minecraft_worldgen_density_router::RouterBuild;
use mcrs_minecraft_worldgen_feature::template::decode_template;
use mcrs_minecraft_worldgen_generator::stages::{DimensionWorldgen, FeatureDecoration};
use mcrs_minecraft_worldgen_generator::structures::Templates;
use mcrs_minecraft_worldgen_generator::world_tables::{
    DimensionInputs, StructureSource, WorldStructures, WorldTables,
};
use mcrs_minecraft_worldgen_seed_map::StructureIndex;
use mcrs_minecraft_worldgen_structure::frozen::DimensionStructureTables;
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
        let vanilla = vanilla_pack(&ClientJar::InstalledOrDownloaded, &Progress::default())?;
        let mut packs = DirectoryPacks::new(arguments.assets.clone(), vanilla);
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
        let files = template_files(&packs, &stack)?;
        let builtin = mcrs_minecraft_worldgen_builtin::templates()?;
        let unreadable = Cell::new(None);
        let templates = |names: &BTreeSet<_>| {
            decode_templates(&files, &builtin, names).unwrap_or_else(|error| {
                unreadable.set(Some(error));
                Templates::new()
            })
        };
        let structures = WorldStructures::freeze(&registries, &blocks, &templates);
        if let Some(error) = unreadable.take() {
            return Err(error);
        }
        let structures = match &entry.generator {
            ChunkGenerator::Noise(generator) => structures?.dimension(
                &registries,
                &StructureSource {
                    dimension: &arguments.dimension,
                    biomes: &generator.biome_source,
                    structures: entry.structures,
                },
            )?,
            ChunkGenerator::Flat(_) | ChunkGenerator::Debug | ChunkGenerator::Plugin(_) => {
                DimensionStructureTables::default()
            }
        };
        let dimension = DimensionInputs {
            name: &arguments.dimension,
            generator: &entry.generator,
            structures,
            min_y: dimension_type.min_y,
            section_count: dimension_type.height >> 4,
        };
        let tables = WorldTables::build(&registries, std::slice::from_ref(&dimension), &templates);
        if let Some(error) = unreadable.take() {
            return Err(error);
        }
        let tables = tables?;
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
        .extend(["mcrs", "beta"].map(str::to_owned));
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

fn preset_dimensions(registries: &Registries) -> anyhow::Result<&DimensionEntries> {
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

// The bytes of each template come from the highest pack of the stack that holds it, overlays and filters included.
fn template_files(
    packs: &DirectoryPacks,
    stack: &PackStack,
) -> anyhow::Result<BTreeMap<ResourceLocationBuf, Vec<u8>>> {
    let mut files = PackFiles::default();
    RootPacks::read(packs)?.read_files(packs, stack, &mut files, ".nbt", |path| {
        path.starts_with("structure/")
    })?;
    let mut templates = BTreeMap::new();
    for file in stack.files(&mut files).visible {
        let name = file
            .relative
            .strip_prefix("structure/")
            .and_then(|path| path.strip_suffix(".nbt"))
            .and_then(|path| ResourceLocationBuf::new(file.namespace, path).ok());
        if let (Some(name), PackContent::Bytes(bytes)) = (name, file.content) {
            templates.insert(name, bytes.into_owned());
        }
    }
    Ok(templates)
}

// A template that is only built into the server comes last.
fn decode_templates(
    files: &BTreeMap<ResourceLocationBuf, Vec<u8>>,
    builtin: &Templates,
    names: &BTreeSet<ResourceLocationBuf>,
) -> anyhow::Result<Templates> {
    let mut templates = Templates::new();
    for name in names {
        let template = match files.get(name) {
            Some(bytes) => {
                decode_template(bytes).with_context(|| format!("the template {name}"))?
            }
            None => match builtin.get(name) {
                Some(template) => template.clone(),
                None => continue,
            },
        };
        templates.insert(name.clone(), template);
    }
    Ok(templates)
}
