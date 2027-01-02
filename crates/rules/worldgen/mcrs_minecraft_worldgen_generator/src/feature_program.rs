use crate::feature_compile::{compile_generator, compile_nested, compile_placed};
use crate::features::FeatureTables;
use crate::generator::{Generator, Nested, Run, StepFeature};
use crate::resolver::{Compiled, Resolver, block_tag};
use crate::trees::build_tree_tables;
use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::DecorationStep;
use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_worldgen_feature::compile::{FeatureCompileError, LoadedFeatures};
use mcrs_minecraft_worldgen_feature::placer::{
    FeatureRow, OreBuffers, PlacerBuffers, TreeBuffers, WorldStates,
};
use mcrs_minecraft_worldgen_feature::proto::{ProcessorList, processor_list};
use mcrs_minecraft_worldgen_feature::template::{FrozenTemplate, TemplateManifest};
use mcrs_minecraft_worldgen_structure::PoolAlias;
use mcrs_minecraft_worldgen_structure::frozen::{
    DimensionStructureTables, ElementId, FrozenElement, FrozenStructure, FrozenStructures, PoolId,
    StructureId, StructureKind,
};
use mcrs_minecraft_worldgen_structure_place::buried_treasure::BuriedTreasureBlocks;
use mcrs_minecraft_worldgen_structure_place::end_city::EndCityChains;
use mcrs_minecraft_worldgen_structure_place::fortress::FortressBlocks;
use mcrs_minecraft_worldgen_structure_place::jungle_temple::JungleTempleBlocks;
use mcrs_minecraft_worldgen_structure_place::mineshaft::MineshaftBlocks;
use mcrs_minecraft_worldgen_structure_place::nether_fossil::NetherFossilBlocks;
use mcrs_minecraft_worldgen_structure_place::ocean_monument::OceanMonumentBlocks;
use mcrs_minecraft_worldgen_structure_place::portal::RuinedPortalBlocks;
use mcrs_minecraft_worldgen_structure_place::scattered::{DesertPyramidBlocks, SwampHutBlocks};
use mcrs_minecraft_worldgen_structure_place::stronghold::StrongholdBlocks;
use mcrs_minecraft_worldgen_structure_place::template::OceanRuinBlocks;
use mcrs_minecraft_worldgen_structure_place::template_piece::{
    IglooBlocks, ignore_structure_and_air,
};
use mcrs_minecraft_worldgen_structure_place::woodland_mansion::WoodlandMansionBlocks;
use mcrs_minecraft_worldgen_template_place::{ChainKind, CompiledChain, compile_chain};
use mcrs_minecraft_worldgen_tree_place::tree_tables::TreeTables;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

pub(crate) enum CompiledElement {
    Single {
        template: Arc<FrozenTemplate>,
        manifest: Arc<TemplateManifest>,
        chain: Option<Arc<CompiledChain>>,
        liquid: Option<LiquidSettings>,
    },
    List(Vec<ElementId>),
    Feature(Nested),
    Empty,
}

#[derive(Clone)]
pub(crate) enum CompiledStructure {
    DesertPyramid(Box<DesertPyramidBlocks>),
    JungleTemple(Box<JungleTempleBlocks>),
    SwampHut(Box<SwampHutBlocks>),
    BuriedTreasure(Box<BuriedTreasureBlocks>),
    Fortress(Box<FortressBlocks>),
    Shipwreck(CompiledChain),
    OceanRuin(Box<OceanRuinBlocks>),
    RuinedPortal(Box<RuinedPortalBlocks>),
    OceanMonument(Box<OceanMonumentBlocks>),
    Mineshaft(Box<MineshaftBlocks>),
    Igloo(Box<IglooBlocks>),
    NetherFossil(Box<NetherFossilBlocks>),
    Stronghold(Box<StrongholdBlocks>),
    EndCity(EndCityChains),
    WoodlandMansion(Box<WoodlandMansionBlocks>),
}

pub(crate) fn biome_climates(
    climate: &BTreeMap<ResourceLocationBuf, BiomeClimate>,
    registries: &Registries,
) -> Result<Arc<[BiomeClimate]>, FeatureCompileError> {
    let biomes = registries
        .registry::<mcrs_minecraft_biome_file::BiomeFile>()
        .ok_or_else(|| FeatureCompileError::UnknownBiome("the biomes are not loaded".to_owned()))?;
    biomes
        .iter()
        .map(|(_, name, _)| {
            climate
                .get(name)
                .copied()
                .ok_or_else(|| FeatureCompileError::UnknownBiome(name.to_string()))
        })
        .collect()
}

pub struct FeatureProgram {
    features: Vec<Vec<StepFeature>>,
    token: Vec<Vec<usize>>,
    slots: Vec<SlotTables>,
    biome_slot: [Option<u16>; 256],
    moss_patch: Option<Box<Generator>>,
    elements: Vec<Option<CompiledElement>>,
    structures: Vec<Option<CompiledStructure>>,
    rungs: Box<[Range<usize>]>,
}

struct SlotTables {
    per_step: Vec<FixedBitSet>,
    carried: FixedBitSet,
}

const DECORATION_STEPS: usize = DecorationStep::TopLayerModification as usize + 1;

const RUNG_STARTS: [usize; 3] = [6, 9, 10];

fn rungs_of(steps: &[Vec<StepFeature>], structures: &[FrozenStructure]) -> Box<[Range<usize>]> {
    let bounds = std::iter::once(0)
        .chain(RUNG_STARTS)
        .chain(std::iter::once(steps.len()))
        .filter(|bound| *bound <= steps.len());
    let mut cuts: Vec<usize> = bounds.collect();
    cuts.dedup();
    cuts.iter()
        .zip(cuts.iter().skip(1))
        .map(|(from, to)| *from..*to)
        .filter(|rung| {
            steps
                .iter()
                .enumerate()
                .any(|(at, step)| rung.contains(&at) && !step.is_empty())
                || structures.iter().any(|s| rung.contains(&(s.step as usize)))
        })
        .collect()
}

fn compile_steps(
    tables: &FeatureTables,
    trees: &Arc<TreeTables>,
    resolver: &Resolver<'_>,
    world: &WorldStates,
    corpus: &LoadedFeatures,
) -> Compiled<Vec<Vec<StepFeature>>> {
    let mut steps = Vec::with_capacity(tables.features.steps.len());

    for (step, features) in tables.features.steps.iter().enumerate() {
        let mut compiled = Vec::with_capacity(features.len());
        for (index, feature) in features.iter().enumerate() {
            let name = feature.id.as_ref().map_or_else(
                || format!("step {step} index {index}"),
                std::string::ToString::to_string,
            );
            let nested = match compile_placed(&feature.placed, trees, resolver, world, corpus) {
                Ok(nested) => nested,
                Err(error) if error.is_unsupported() => {
                    tracing::warn!(feature = %name, %error, "the feature places nothing");
                    Nested {
                        placement: Vec::new(),
                        generator: None,
                    }
                }
                Err(error) => return Err(error.within(name)),
            };
            compiled.push(StepFeature { name, nested });
        }
        steps.push(compiled);
    }
    Ok(steps)
}

impl FeatureProgram {
    pub fn build(
        tables: &FeatureTables,
        corpus: &LoadedFeatures,
        blocks: &BlockDefinitions,
        registries: &Registries,
        world_seed: i64,
        structures: Option<(&FrozenStructures, &[StructureId])>,
        world: &WorldStates,
    ) -> Result<Self, FeatureCompileError> {
        let biomes = registries
            .registry::<mcrs_minecraft_biome_file::BiomeFile>()
            .ok_or_else(|| {
                FeatureCompileError::UnknownBiome("the biomes are not loaded".to_owned())
            })?;
        let climate = biome_climates(&tables.climate, registries)?;
        let resolver = Resolver::new(
            blocks,
            registries,
            world_seed,
            &climate,
            &corpus.block_state_providers,
        )?;
        let trees = Arc::new(build_tree_tables(&resolver).map_err(|e| e.within("tree tables"))?);
        let mut steps = compile_steps(tables, &trees, &resolver, world, corpus)?;
        steps.resize_with(steps.len().max(DECORATION_STEPS), Vec::new);

        let tokens = tables.features.token.iter().flatten().count();
        let mut biome_slot = [None; 256];
        let mut slots = Vec::with_capacity(tables.biome_order.len());
        for (id, per_step) in tables.biome_order.iter().zip(&tables.features.per_biome) {
            if let Some(id) = biomes.by_name(id)
                && let Ok(byte) = id.narrow()
            {
                biome_slot[usize::from(byte)] = Some(slots.len() as u16);
            }
            let mut carried = FixedBitSet::with_capacity(tokens);
            for (row, present) in tables.features.token.iter().zip(per_step) {
                carried.extend(
                    row.iter()
                        .enumerate()
                        .filter(|(index, _)| present.contains(*index))
                        .map(|(_, token)| *token),
                );
            }
            slots.push(SlotTables {
                per_step: per_step.clone(),
                carried,
            });
        }

        let moss_id = mcrs_minecraft_worldgen_feature::feature_keys::PALE_MOSS_PATCH
            .location()
            .to_buf();
        let moss_patch = corpus
            .features
            .get(&moss_id)
            .map(|feature| {
                compile_generator(feature, &trees, &resolver, world, corpus)
                    .map(Box::new)
                    .map_err(|e| e.within(&moss_id))
            })
            .transpose()?;

        let (elements, compiled_structures) = match structures {
            Some((frozen, placed)) => (
                compile_elements(
                    frozen,
                    &reachable_elements(frozen, placed),
                    &trees,
                    &resolver,
                    world,
                    corpus,
                )?,
                compile_structures(frozen, placed, &resolver, world)?,
            ),
            None => (Vec::new(), Vec::new()),
        };

        Ok(FeatureProgram {
            rungs: rungs_of(
                &steps,
                structures.map_or(&[][..], |(frozen, _)| frozen.structures()),
            ),
            features: steps,
            token: tables.features.token.clone(),
            slots,
            biome_slot,
            moss_patch,
            elements,
            structures: compiled_structures,
        })
    }

    pub(crate) fn element(&self, id: ElementId) -> Option<&CompiledElement> {
        self.elements.get(id.0 as usize).and_then(Option::as_ref)
    }

    pub(crate) fn structure(&self, id: StructureId) -> Option<&CompiledStructure> {
        self.structures
            .get(usize::from(id.0))
            .and_then(Option::as_ref)
    }

    pub(crate) fn rows<'a>(
        &'a self,
        present: &'a [FixedBitSet],
        steps: Range<usize>,
    ) -> impl Iterator<Item = FeatureRow<'a, StepFeature>> {
        let rows = self.features.iter().zip(present).enumerate();
        rows.skip(steps.start)
            .take(steps.len())
            .map(|(step, (row, present))| FeatureRow {
                step,
                features: row.as_slice(),
                present,
            })
    }

    #[must_use]
    pub(crate) fn rung_steps(&self, rung: usize) -> Option<Range<usize>> {
        self.rungs.get(rung).cloned()
    }

    #[must_use]
    pub(crate) fn rung_count(&self) -> usize {
        self.rungs.len()
    }

    pub fn slot_of(&self, palette_biome: u8) -> Option<usize> {
        self.biome_slot[usize::from(palette_biome)].map(usize::from)
    }

    pub fn carries(&self, palette_biome: u8, step: usize, index: usize) -> bool {
        self.slot_of(palette_biome)
            .and_then(|slot| self.slots.get(slot))
            .is_some_and(|slot| {
                self.token
                    .get(step)
                    .and_then(|row| row.get(index))
                    .is_some_and(|token| slot.carried.contains(*token))
            })
    }

    pub fn present(&self, slots: &[usize], present: &mut Vec<FixedBitSet>) {
        present.resize_with(self.features.len(), FixedBitSet::new);
        for (bits, features) in present.iter_mut().zip(&self.features) {
            bits.clear();
            bits.grow(features.len());
        }
        let selected = self
            .slots
            .iter()
            .enumerate()
            .filter(|(slot, _)| slots.contains(slot));
        for (_, slot) in selected {
            for (wanted, bits) in present.iter_mut().zip(&slot.per_step) {
                wanted.union_with(bits);
            }
        }
    }

    pub fn run<'a>(
        &'a self,
        nested: &'a mut Vec<PlacerBuffers>,
        ore: &'a mut OreBuffers,
        tree: &'a mut Vec<TreeBuffers>,
    ) -> Run<'a> {
        Run {
            spawns: Vec::new(),
            moss_patch: self.moss_patch.as_deref(),
            nested,
            ore,
            tree,
        }
    }

    pub fn generator_at(&self, step: usize, index: usize) -> Option<&Generator> {
        self.features
            .get(step)?
            .get(index)?
            .nested
            .generator
            .as_ref()
    }
}

pub(crate) fn placed_of(tables: &DimensionStructureTables) -> Vec<StructureId> {
    tables
        .live
        .iter()
        .flat_map(|(_, structures)| structures.iter().copied())
        .collect()
}

pub(crate) fn reachable_elements(frozen: &FrozenStructures, placed: &[StructureId]) -> FixedBitSet {
    let mut pools = Vec::new();
    for structure in placed.iter().filter_map(|id| frozen.structure(*id)) {
        if let StructureKind::Jigsaw { start_pool, config } = &structure.kind {
            pools.push(*start_pool);
            push_alias_targets(frozen, &config.pool_aliases, &mut pools);
        }
    }
    let mut seen = FixedBitSet::with_capacity(frozen.pools().len());
    let mut reached = FixedBitSet::with_capacity(frozen.elements().len());
    let mut elements = Vec::new();
    loop {
        while let Some(element) = elements.pop() {
            let ElementId(index) = element;
            if reached.put(index as usize) {
                continue;
            }
            match frozen.element(element) {
                Some(FrozenElement::Single { template, .. }) => {
                    let jigsaws = frozen
                        .manifest(*template)
                        .into_iter()
                        .flat_map(|manifest| manifest.jigsaws.iter().flatten());
                    pools.extend(jigsaws.filter_map(|jigsaw| frozen.pool_id(&jigsaw.pool)));
                }
                Some(FrozenElement::List { elements: list, .. }) => {
                    elements.extend_from_slice(list);
                }
                _ => {}
            }
        }
        let Some(id) = pools.pop() else {
            return reached;
        };
        if let Some(pool) = frozen.pool(id)
            && !seen.put(usize::from(id.0))
        {
            pools.push(pool.fallback);
            elements.extend_from_slice(&pool.expanded);
        }
    }
}

fn push_alias_targets(frozen: &FrozenStructures, aliases: &[PoolAlias], pools: &mut Vec<PoolId>) {
    for alias in aliases {
        match alias {
            PoolAlias::Direct { target, .. } => {
                pools.extend(frozen.pool_id(target));
            }
            PoolAlias::Random { targets, .. } => pools.extend(
                targets
                    .0
                    .iter()
                    .filter_map(|target| frozen.pool_id(&target.data)),
            ),
            PoolAlias::RandomGroup { groups } => {
                for group in &groups.0 {
                    push_alias_targets(frozen, &group.data, pools);
                }
            }
        }
    }
}

fn compile_elements(
    frozen: &FrozenStructures,
    reached: &FixedBitSet,
    trees: &Arc<TreeTables>,
    resolver: &Resolver<'_>,
    world: &WorldStates,
    corpus: &LoadedFeatures,
) -> Compiled<Vec<Option<CompiledElement>>> {
    type ChainEntry<'a> = ((&'a Holder<ProcessorList>, ChainKind), Arc<CompiledChain>);
    let mut chains: Vec<ChainEntry<'_>> = Vec::new();
    frozen
        .elements()
        .iter()
        .enumerate()
        .map(|(index, element)| {
            if !reached.contains(index) {
                return Ok(None);
            }
            let within =
                |error: FeatureCompileError| error.within(format!("template pool element {index}"));
            Ok(Some(match element {
                FrozenElement::Single {
                    template,
                    legacy,
                    processors,
                    projection,
                    liquid_settings,
                } => {
                    let kind = ChainKind::Piece {
                        projection: *projection,
                        legacy: *legacy,
                    };
                    let key = (processors, kind);
                    let chain = if let Some((_, chain)) = chains.iter().find(|(k, _)| *k == key) {
                        Some(Arc::clone(chain))
                    } else {
                        let list = match processors {
                            Holder::Reference(id) => {
                                corpus.processor_lists.get(id).ok_or_else(|| {
                                    within(FeatureCompileError::UnknownProcessorList(id.clone()))
                                })?
                            }
                            Holder::Inline(list) => list,
                        };
                        match compile_chain(
                            processor_list(list),
                            kind,
                            resolver,
                            resolver.world_seed,
                        ) {
                            Ok(chain) => {
                                let chain = Arc::new(chain);
                                chains.push((key, Arc::clone(&chain)));
                                Some(chain)
                            }
                            Err(error) if error.is_unsupported() => {
                                tracing::warn!(
                                    element = index,
                                    %error,
                                    "the pool element places nothing"
                                );
                                None
                            }
                            Err(error) => return Err(within(error)),
                        }
                    };
                    let loaded = frozen.template(*template).ok_or_else(|| {
                        within(FeatureCompileError::UnknownTemplateNumber(template.0))
                    })?;
                    CompiledElement::Single {
                        template: Arc::clone(&loaded.template),
                        manifest: Arc::clone(&loaded.manifest),
                        chain,
                        liquid: *liquid_settings,
                    }
                }
                FrozenElement::List { elements, .. } => CompiledElement::List(elements.clone()),
                FrozenElement::Feature { feature, .. } => CompiledElement::Feature(
                    compile_nested(feature, trees, resolver, world, corpus).map_err(within)?,
                ),
                FrozenElement::Empty => CompiledElement::Empty,
            }))
        })
        .collect()
}

fn compile_structures(
    frozen: &FrozenStructures,
    placed: &[StructureId],
    resolver: &Resolver<'_>,
    world: &WorldStates,
) -> Compiled<Vec<Option<CompiledStructure>>> {
    frozen
        .structures()
        .iter()
        .zip(0..=u16::MAX)
        .map(|(structure, number)| {
            if !placed.contains(&StructureId(number)) {
                return Ok(None);
            }
            Ok(match &structure.kind {
                StructureKind::DesertPyramid => Some(CompiledStructure::DesertPyramid(Box::new(
                    DesertPyramidBlocks::compile(resolver, world, resolver.world_seed)
                        .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::JungleTemple => Some(CompiledStructure::JungleTemple(Box::new(
                    JungleTempleBlocks::compile(resolver, world)
                        .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::SwampHut => Some(CompiledStructure::SwampHut(Box::new(
                    SwampHutBlocks::compile(resolver, world)
                        .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::BuriedTreasure => Some(CompiledStructure::BuriedTreasure(Box::new(
                    BuriedTreasureBlocks::compile(resolver, world)
                        .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::Fortress => Some(CompiledStructure::Fortress(Box::new(
                    FortressBlocks::compile(resolver, world)
                        .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::Shipwreck { .. } => Some(CompiledStructure::Shipwreck(
                    ignore_structure_and_air(resolver)
                        .map_err(|error| error.within(&structure.id))?,
                )),
                StructureKind::OceanRuin(config) => Some(CompiledStructure::OceanRuin(Box::new(
                    OceanRuinBlocks::compile(resolver, config.biome_temp, resolver.world_seed)
                        .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::RuinedPortal { setups, .. } => {
                    let features_cannot_replace = block_tag(
                        mcrs_minecraft_block_key::block_tag_keys::FEATURES_CANNOT_REPLACE,
                    );
                    Some(CompiledStructure::RuinedPortal(Box::new(
                        RuinedPortalBlocks::compile(
                            setups,
                            resolver,
                            &features_cannot_replace,
                            resolver.world_seed,
                        )
                        .map_err(|error| error.within(&structure.id))?,
                    )))
                }
                StructureKind::OceanMonument { .. } => {
                    Some(CompiledStructure::OceanMonument(Box::new(
                        OceanMonumentBlocks::compile(resolver, world)
                            .map_err(|error| error.within(&structure.id))?,
                    )))
                }
                StructureKind::Mineshaft {
                    mineshaft_type,
                    blocking,
                } => Some(CompiledStructure::Mineshaft(Box::new(
                    MineshaftBlocks::compile(
                        resolver,
                        world,
                        *mineshaft_type,
                        Arc::clone(blocking),
                    )
                    .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::Igloo => Some(CompiledStructure::Igloo(Box::new(
                    IglooBlocks::compile(resolver).map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::NetherFossil { .. } => {
                    Some(CompiledStructure::NetherFossil(Box::new(
                        NetherFossilBlocks::compile(resolver, resolver.world_seed)
                            .map_err(|error| error.within(&structure.id))?,
                    )))
                }
                StructureKind::Stronghold => Some(CompiledStructure::Stronghold(Box::new(
                    StrongholdBlocks::compile(resolver, world)
                        .map_err(|error| error.within(&structure.id))?,
                ))),
                StructureKind::EndCity => Some(CompiledStructure::EndCity(
                    EndCityChains::compile(resolver)
                        .map_err(|error| error.within(&structure.id))?,
                )),
                StructureKind::WoodlandMansion => {
                    Some(CompiledStructure::WoodlandMansion(Box::new(
                        WoodlandMansionBlocks::compile(resolver)
                            .map_err(|error| error.within(&structure.id))?,
                    )))
                }
                StructureKind::Jigsaw { .. } | StructureKind::Unplaced => None,
            })
        })
        .collect()
}
