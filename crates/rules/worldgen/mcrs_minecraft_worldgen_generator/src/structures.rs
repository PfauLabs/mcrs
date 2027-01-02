use fixedbitset::FixedBitSet;
use glam::IVec3;
use mcrs_minecraft_biome::DecorationStep;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_entity::spawn_condition::SpawnSelector;
use mcrs_minecraft_registries::{IdSet as Ids, KeySet, Named, Registries, Tags};
use mcrs_minecraft_resource::{Registered, ResourceLocation, ResourceLocationBuf, TagKey};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError};
use mcrs_minecraft_worldgen_feature::placer::BiomeMask;
use mcrs_minecraft_worldgen_feature::pool::{PoolElement, TemplatePool};
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_minecraft_worldgen_feature::template::TemplateError;
use mcrs_minecraft_worldgen_feature::template::{
    FrozenTemplate, Template, TemplateManifest, bounding_box,
};
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_structure::frozen::{
    ElementId, FrozenElement, FrozenSet, FrozenStructure, FrozenStructures,
    FrozenStructuresBuilder, OceanRuinConfig, PoolId, SetId, StructureId, StructureKind, TableFull,
    TemplateId,
};
use mcrs_minecraft_worldgen_structure::piece::TERRAIN_MARGIN;
use mcrs_minecraft_worldgen_structure::placement::{FrozenPlacement, NonPositiveSpacing};
use mcrs_minecraft_worldgen_structure::spawn_condition::{
    IdSet, VariantFreezeError, VariantTable, VariantTables,
};
use mcrs_minecraft_worldgen_structure::structure_templates;
use mcrs_minecraft_worldgen_structure::{
    JigsawConfig, PoolAlias, Structure, StructurePlacement, StructureSet, TerrainAdaptation,
};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub struct StructureInputs<'a, T> {
    pub sets: &'a BTreeMap<ResourceLocationBuf, StructureSet>,
    pub structures: &'a BTreeMap<ResourceLocationBuf, Structure>,
    pub pools: &'a BTreeMap<ResourceLocationBuf, TemplatePool>,
    pub placed: &'a BTreeSet<ResourceLocationBuf>,
    pub templates: &'a T,
    pub blocks: &'a BlockDefinitions,
    pub registries: &'a Registries,
    pub variants: &'a VariantInputs<'a>,
}

#[derive(Default)]
pub struct VariantInputs<'a> {
    pub cats: Option<&'a BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<Named>>>>,
    pub cat_sounds: &'a [ResourceLocationBuf],
    pub chickens: Option<&'a BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<Named>>>>,
    pub chicken_sounds: &'a [ResourceLocationBuf],
    pub zombie_nautiluses: Option<&'a BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<Named>>>>,
}

pub type Templates = BTreeMap<ResourceLocationBuf, Template>;

const MAX_JIGSAW_RANGE: i32 = 128;

pub fn freeze<T>(inputs: &StructureInputs<'_, T>) -> Result<FrozenStructures, StructureFreezeError>
where
    T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
{
    let mut frozen = FrozenStructuresBuilder::default();
    freeze_pools(inputs, &mut frozen)?;
    freeze_structure_templates(inputs, &mut frozen)?;
    freeze_structures(inputs, &mut frozen)?;
    freeze_sets(inputs, &mut frozen)?;
    let variants = freeze_variants(inputs, frozen.tables())?;
    Ok(frozen.build(variants))
}

fn structure_id_set<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &FrozenStructures,
    keys: &KeySet<mcrs_minecraft_worldgen_key::registry_keys::Structure>,
) -> Result<IdSet, SetResolveError> {
    let (set, tags) = resolved(inputs.registries, keys)?;
    let mut mask = FixedBitSet::with_capacity(frozen.structures().len());
    for id in set.ids(&tags) {
        let name = Namer::name(inputs.registries, id).ok_or(SetResolveError::StructureNumber {
            number: id.number(),
        })?;
        let loaded = frozen
            .structure_id(name)
            .ok_or_else(|| SetResolveError::StructureNotLoaded { name: name.clone() })?;
        mask.insert(usize::from(loaded.0));
    }
    Ok(Arc::new(mask))
}

fn freeze_variants<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &FrozenStructures,
) -> Result<VariantTables, StructureFreezeError> {
    let table = |registry: ResourceLocation<'static>,
                 entries: Option<&BTreeMap<ResourceLocationBuf, Vec<SpawnSelector<Named>>>>|
     -> Result<VariantTable, StructureFreezeError> {
        let Some(entries) = entries else {
            return Ok(VariantTable::default());
        };
        VariantTable::freeze(
            entries
                .iter()
                .map(|(id, selectors)| (id.clone(), selectors.as_slice())),
            |keys| structure_id_set(inputs, frozen, keys),
            |keys| biome_mask(inputs.registries, keys),
        )
        .map_err(|reason| StructureFreezeError::Variants {
            registry: registry.to_buf(),
            reason: Box::new(reason),
        })
    };
    Ok(VariantTables {
        cats: table(
            mcrs_minecraft_entity_data_key::registry_keys::CAT_VARIANT.location(),
            inputs.variants.cats,
        )?,
        cat_sounds: inputs.variants.cat_sounds.to_vec(),
        chickens: table(
            mcrs_minecraft_entity_data_key::registry_keys::CHICKEN_VARIANT.location(),
            inputs.variants.chickens,
        )?,
        chicken_sounds: inputs.variants.chicken_sounds.to_vec(),
        zombie_nautiluses: table(
            mcrs_minecraft_entity_data_key::registry_keys::ZOMBIE_NAUTILUS_VARIANT.location(),
            inputs.variants.zombie_nautiluses,
        )?,
    })
}

fn resolved<R: Registered>(
    registries: &Registries,
    keys: &KeySet<R>,
) -> Result<(Ids<R>, Tags<R>), SetResolveError> {
    let set = Ids::resolve(keys.clone(), registries).map_err(|reason| {
        SetResolveError::KeysNotResolved {
            keys: format!("{keys:?}"),
            reason,
        }
    })?;
    let tags = registries
        .tags::<R>()
        .ok_or_else(|| SetResolveError::KeysNotLoaded {
            keys: format!("{keys:?}"),
        })?;
    Ok((set, tags))
}

fn biome_mask(registries: &Registries, keys: &KeySet<Biome>) -> Result<BiomeMask, SetResolveError> {
    let (set, tags) = resolved(registries, keys)?;
    let mut mask = FixedBitSet::new();
    mask.extend(set.ids(&tags).map(Id::index));
    Ok(Arc::new(mask))
}

fn structure_biomes(
    registries: &Registries,
    id: &ResourceLocationBuf,
    structure: &Structure,
) -> Result<BiomeMask, StructureFreezeError> {
    biome_mask(registries, &structure.settings().biomes).map_err(|reason| {
        StructureFreezeError::Biomes {
            owner: id.clone(),
            reason,
        }
    })
}

fn biome_tag_mask<T>(
    inputs: &StructureInputs<'_, T>,
    owner: &ResourceLocationBuf,
    key: TagKey<'static, Biome>,
) -> Result<BiomeMask, StructureFreezeError> {
    biome_mask(inputs.registries, &KeySet::Tag(key.into())).map_err(|_| {
        StructureFreezeError::NamesBiomeTag {
            owner: owner.clone(),
            tag: key.to_string(),
        }
    })
}

fn freeze_pools<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &mut FrozenStructuresBuilder,
) -> Result<(), StructureFreezeError>
where
    T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
{
    let mut reached = ReachedPools::new(inputs.pools);
    for structure in inputs
        .placed
        .iter()
        .filter_map(|id| inputs.structures.get(id))
    {
        if let Structure::Jigsaw { jigsaw, .. } = structure {
            reached.reach(frozen, &jigsaw.start_pool)?;
            reached.reach_aliased(frozen, &jigsaw.pool_aliases)?;
        }
    }
    while !reached.pending.is_empty() {
        let round = std::mem::take(&mut reached.pending);
        let mut names = BTreeSet::new();
        for entry in round.iter().flat_map(|reached| &reached.pool.elements) {
            element_templates(&entry.element, &mut names);
        }
        let loaded = load_missing(inputs, frozen.tables(), names);
        for pool in round {
            freeze_pool(inputs, &loaded, frozen, &mut reached, pool)?;
        }
    }
    Ok(())
}

fn element_templates(element: &PoolElement, names: &mut BTreeSet<ResourceLocationBuf>) {
    match element {
        PoolElement::Single(single) | PoolElement::LegacySingle(single) => {
            names.insert(single.location.clone());
        }
        PoolElement::List { elements, .. } => {
            for element in elements {
                element_templates(element, names);
            }
        }
        PoolElement::Feature { .. } | PoolElement::Empty {} => {}
    }
}

fn load_missing<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &FrozenStructures,
    mut names: BTreeSet<ResourceLocationBuf>,
) -> Templates
where
    T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
{
    names.retain(|name| frozen.template_id(name.into()).is_none());
    if names.is_empty() {
        return Templates::new();
    }
    (inputs.templates)(&names)
}

fn freeze_pool<'a, T>(
    inputs: &StructureInputs<'a, T>,
    loaded: &Templates,
    frozen: &mut FrozenStructuresBuilder,
    reached: &mut ReachedPools<'a>,
    ReachedPool { id, name, pool }: ReachedPool<'_>,
) -> Result<(), StructureFreezeError> {
    let fallback =
        reached
            .reach(frozen, &pool.fallback)?
            .ok_or_else(|| StructureFreezeError::NamesPool {
                owner: name.clone(),
                pool: pool.fallback.clone(),
            })?;
    let known_templates = frozen.tables().templates().len();
    let mut expanded = Vec::new();
    let mut max_size = 0;
    for entry in &pool.elements {
        let (element, span) = freeze_element(inputs, loaded, frozen, name, &entry.element, None)?;
        if let Some((min_y, max_y)) = span {
            max_size = max_size.max(max_y - min_y + 1);
        }
        expanded.extend(std::iter::repeat_n(element, entry.weight.0 as usize));
    }
    let targets: Vec<ResourceLocationBuf> = frozen
        .tables()
        .templates()
        .iter()
        .skip(known_templates)
        .flat_map(|loaded| loaded.manifest.jigsaws.iter().flatten())
        .map(|jigsaw| jigsaw.pool.clone())
        .collect();
    for target in &targets {
        reached.reach(frozen, target)?;
    }
    frozen.fill_pool(id, fallback, expanded, max_size);
    Ok(())
}

struct ReachedPool<'a> {
    id: PoolId,
    name: &'a ResourceLocationBuf,
    pool: &'a TemplatePool,
}

struct ReachedPools<'a> {
    loaded: &'a BTreeMap<ResourceLocationBuf, TemplatePool>,
    pending: Vec<ReachedPool<'a>>,
}

impl<'a> ReachedPools<'a> {
    fn new(loaded: &'a BTreeMap<ResourceLocationBuf, TemplatePool>) -> Self {
        Self {
            loaded,
            pending: Vec::new(),
        }
    }

    fn reach(
        &mut self,
        frozen: &mut FrozenStructuresBuilder,
        name: &ResourceLocationBuf,
    ) -> Result<Option<PoolId>, StructureFreezeError> {
        if let Some(id) = frozen.tables().pool_id(name) {
            return Ok(Some(id));
        }
        let Some((name, pool)) = self.loaded.get_key_value(name) else {
            return Ok(None);
        };
        let id = frozen.declare_pool(name)?;
        self.pending.push(ReachedPool { id, name, pool });
        Ok(Some(id))
    }

    fn reach_aliased(
        &mut self,
        frozen: &mut FrozenStructuresBuilder,
        aliases: &[PoolAlias],
    ) -> Result<(), StructureFreezeError> {
        for binding in aliases {
            match binding {
                PoolAlias::Direct { target, .. } => {
                    self.reach(frozen, target)?;
                }
                PoolAlias::Random { targets, .. } => {
                    for target in &targets.0 {
                        self.reach(frozen, &target.data)?;
                    }
                }
                PoolAlias::RandomGroup { groups } => {
                    for group in &groups.0 {
                        self.reach_aliased(frozen, &group.data)?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn freeze_element<T>(
    inputs: &StructureInputs<'_, T>,
    loaded: &Templates,
    frozen: &mut FrozenStructuresBuilder,
    pool: &ResourceLocationBuf,
    element: &PoolElement,
    imposed: Option<Projection>,
) -> Result<(ElementId, Option<(i32, i32)>), StructureFreezeError> {
    let (element, span) = match element {
        PoolElement::Single(single) | PoolElement::LegacySingle(single) => {
            let (template, size) = freeze_template(inputs, loaded, frozen, pool, &single.location)?;
            let bounds = bounding_box(size, IVec3::ZERO, Rotation::None, Mirror::None, IVec3::ZERO);
            (
                FrozenElement::Single {
                    template,
                    legacy: matches!(element, PoolElement::LegacySingle(_)),
                    processors: single.processors.clone(),
                    projection: imposed.unwrap_or(single.projection),
                    liquid_settings: single.override_liquid_settings,
                },
                Some((bounds.min.y, bounds.max.y)),
            )
        }
        PoolElement::List {
            elements,
            projection,
        } => {
            let projection = imposed.unwrap_or(*projection);
            let mut ids = Vec::with_capacity(elements.len());
            let mut span: Option<(i32, i32)> = None;
            for inner in elements {
                let (id, inner_span) =
                    freeze_element(inputs, loaded, frozen, pool, inner, Some(projection))?;
                ids.push(id);
                if let Some((min_y, max_y)) = inner_span {
                    span = Some(match span {
                        Some((lo, hi)) => (lo.min(min_y), hi.max(max_y)),
                        None => (min_y, max_y),
                    });
                }
            }
            if span.is_none() {
                return Err(StructureFreezeError::EmptyListElement { pool: pool.clone() });
            }
            (
                FrozenElement::List {
                    elements: ids,
                    projection,
                },
                span,
            )
        }
        PoolElement::Feature {
            feature,
            projection,
        } => (
            FrozenElement::Feature {
                feature: feature.clone(),
                projection: imposed.unwrap_or(*projection),
            },
            Some((0, 0)),
        ),
        PoolElement::Empty {} => (FrozenElement::Empty, None),
    };
    Ok((frozen.add_element(element)?, span))
}

fn freeze_template<T>(
    inputs: &StructureInputs<'_, T>,
    loaded: &Templates,
    frozen: &mut FrozenStructuresBuilder,
    pool: &ResourceLocationBuf,
    location: &ResourceLocationBuf,
) -> Result<(TemplateId, [u16; 3]), StructureFreezeError> {
    if let Some(known) = frozen.tables().sized_template(location.into()) {
        return Ok(known);
    }
    if let Some(template) = loaded.get(location) {
        freeze_loaded_template(inputs, frozen, location, template)
    } else {
        tracing::warn!(%pool, %location, "the template is not loaded; the element places nothing");
        push_template(
            frozen,
            location,
            FrozenTemplate::empty(),
            TemplateManifest::empty(),
        )
    }
}

fn freeze_structure_templates<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &mut FrozenStructuresBuilder,
) -> Result<(), StructureFreezeError>
where
    T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
{
    let named: Vec<(&ResourceLocationBuf, ResourceLocationBuf)> = inputs
        .placed
        .iter()
        .filter_map(|id| Some((id, inputs.structures.get(id)?)))
        .flat_map(|(id, structure)| {
            structure
                .templates()
                .iter()
                .map(move |name| (id, name.to_buf()))
        })
        .collect();
    let names = named.iter().map(|(_, name)| name.clone()).collect();
    let loaded = load_missing(inputs, frozen.tables(), names);
    for (structure, name) in named {
        if frozen.tables().template_id((&name).into()).is_some() {
            continue;
        }
        let Some(template) = loaded.get(&name) else {
            return Err(StructureFreezeError::NamesTemplate {
                owner: structure.clone(),
                template: name,
            });
        };
        freeze_loaded_template(inputs, frozen, &name, template)?;
    }
    Ok(())
}

fn freeze_loaded_template<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &mut FrozenStructuresBuilder,
    location: &ResourceLocationBuf,
    template: &Template,
) -> Result<(TemplateId, [u16; 3]), StructureFreezeError> {
    let (template, manifest) = template.freeze(location, inputs.blocks)?;
    push_template(frozen, location, template, manifest)
}

fn push_template(
    frozen: &mut FrozenStructuresBuilder,
    location: &ResourceLocationBuf,
    template: FrozenTemplate,
    manifest: TemplateManifest,
) -> Result<(TemplateId, [u16; 3]), StructureFreezeError> {
    let size = manifest.size;
    let id = frozen.add_template(location.clone(), template, manifest)?;
    Ok((id, size))
}

fn path_then_namespace(a: &ResourceLocationBuf, b: &ResourceLocationBuf) -> Ordering {
    a.path()
        .cmp(b.path())
        .then_with(|| a.namespace().cmp(b.namespace()))
}

fn pool_named(
    frozen: &FrozenStructures,
    owner: &ResourceLocationBuf,
    name: &ResourceLocationBuf,
) -> Result<PoolId, StructureFreezeError> {
    frozen
        .pool_id(name)
        .ok_or_else(|| StructureFreezeError::NamesPool {
            owner: owner.clone(),
            pool: name.clone(),
        })
}

fn freeze_jigsaw(
    id: &ResourceLocationBuf,
    jigsaw: &JigsawConfig,
    adaptation: TerrainAdaptation,
    frozen: &FrozenStructures,
) -> Result<StructureKind, StructureFreezeError> {
    let start_pool = pool_named(frozen, id, &jigsaw.start_pool)?;
    let margin = if adaptation == TerrainAdaptation::None {
        0
    } else {
        TERRAIN_MARGIN
    };
    let range = jigsaw.max_distance_from_center.horizontal() + margin;
    if range > MAX_JIGSAW_RANGE {
        return Err(StructureFreezeError::JigsawRange {
            owner: id.clone(),
            distance: jigsaw.max_distance_from_center.horizontal(),
            margin,
            max: MAX_JIGSAW_RANGE,
        });
    }
    let mut aliases = BTreeSet::new();
    let mut roots = vec![start_pool];
    check_aliases(id, &jigsaw.pool_aliases, frozen, &mut aliases, &mut roots)?;
    check_jigsaw_targets(id, roots, &aliases, frozen)?;
    Ok(StructureKind::Jigsaw {
        start_pool,
        config: jigsaw.clone(),
    })
}

fn freeze_structures<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &mut FrozenStructuresBuilder,
) -> Result<(), StructureFreezeError>
where
    T: Fn(&BTreeSet<ResourceLocationBuf>) -> Templates,
{
    let mut ordered: Vec<(&ResourceLocationBuf, &Structure)> = inputs.structures.iter().collect();
    ordered.sort_by(|a, b| path_then_namespace(a.0, b.0));
    let mut per_step: BTreeMap<DecorationStep, u32> = BTreeMap::new();
    for (id, structure) in ordered {
        let settings = structure.settings();
        let step_index = per_step.entry(settings.step).or_default();
        let biomes = structure_biomes(inputs.registries, id, structure)?;
        let placed = inputs.placed.contains(id);
        let templates = |names: &[ResourceLocation<'static>]| {
            names
                .iter()
                .map(|name| {
                    frozen.tables().template_id(*name).ok_or_else(|| {
                        StructureFreezeError::NamesTemplate {
                            owner: id.clone(),
                            template: name.to_buf(),
                        }
                    })
                })
                .collect::<Result<Vec<TemplateId>, _>>()
        };
        let kind = match structure {
            _ if !placed => StructureKind::Unplaced,
            Structure::Jigsaw { jigsaw, .. } => {
                freeze_jigsaw(id, jigsaw, settings.terrain_adaptation, frozen.tables())?
            }
            Structure::BuriedTreasure { .. } => StructureKind::BuriedTreasure,
            Structure::DesertPyramid { .. } => StructureKind::DesertPyramid,
            Structure::EndCity { .. } => StructureKind::EndCity,
            Structure::Fortress { .. } => StructureKind::Fortress,
            Structure::Igloo { .. } => StructureKind::Igloo,
            Structure::JungleTemple { .. } => StructureKind::JungleTemple,
            Structure::Mineshaft { mineshaft_type, .. } => StructureKind::Mineshaft {
                mineshaft_type: *mineshaft_type,
                blocking: biome_tag_mask(
                    inputs,
                    id,
                    mcrs_minecraft_worldgen_key::biome_tag_keys::MINESHAFT_BLOCKING,
                )?,
            },
            Structure::NetherFossil { height, .. } => StructureKind::NetherFossil {
                height: *height,
                templates: templates(structure_templates::NETHER_FOSSIL)?,
            },
            Structure::OceanMonument { .. } => StructureKind::OceanMonument {
                surrounding: biome_tag_mask(
                    inputs,
                    id,
                    mcrs_minecraft_worldgen_key::biome_tag_keys::REQUIRED_OCEAN_MONUMENT_SURROUNDING,
                )?,
            },
            Structure::OceanRuin {
                biome_temp,
                large_probability,
                cluster_probability,
                ..
            } => StructureKind::OceanRuin(OceanRuinConfig {
                biome_temp: *biome_temp,
                large_probability: large_probability.0 as f32,
                cluster_probability: cluster_probability.0 as f32,
                frequent_drowned: biome_tag_mask(
                    inputs,
                    id,
                    mcrs_minecraft_worldgen_key::biome_tag_keys::MORE_FREQUENT_DROWNED_SPAWNS,
                )?,
            }),
            Structure::RuinedPortal { setups, .. } => {
                let portals = templates(structure_templates::PORTALS)?;
                let giant_portals = templates(structure_templates::GIANT_PORTALS)?;
                StructureKind::RuinedPortal {
                    setups: setups.0.clone(),
                    portals,
                    giant_portals,
                }
            }
            Structure::Shipwreck { is_beached, .. } => StructureKind::Shipwreck {
                is_beached: *is_beached,
                templates: templates(if *is_beached {
                    structure_templates::SHIPWRECK_BEACHED
                } else {
                    structure_templates::SHIPWRECK_OCEAN
                })?,
            },
            Structure::Stronghold { .. } => StructureKind::Stronghold,
            Structure::SwampHut { .. } => StructureKind::SwampHut,
            Structure::WoodlandMansion { .. } => StructureKind::WoodlandMansion,
        };
        frozen.add_structure(FrozenStructure {
            id: id.clone(),
            step: settings.step,
            step_index: *step_index,
            adaptation: settings.terrain_adaptation,
            biomes,
            kind,
        })?;
        *step_index += 1;
    }
    Ok(())
}

fn check_aliases(
    structure: &ResourceLocationBuf,
    aliases: &[PoolAlias],
    frozen: &FrozenStructures,
    seen: &mut BTreeSet<ResourceLocationBuf>,
    targets: &mut Vec<PoolId>,
) -> Result<(), StructureFreezeError> {
    let claim = |seen: &mut BTreeSet<ResourceLocationBuf>, alias: &ResourceLocationBuf| {
        if seen.insert(alias.clone()) {
            Ok(())
        } else {
            Err(StructureFreezeError::PoolAliasTwice {
                owner: structure.clone(),
                alias: alias.clone(),
            })
        }
    };
    let resolve = |target: &ResourceLocationBuf| pool_named(frozen, structure, target);
    for binding in aliases {
        match binding {
            PoolAlias::Direct { alias, target } => {
                claim(seen, alias)?;
                targets.push(resolve(target)?);
            }
            PoolAlias::Random {
                alias,
                targets: choices,
            } => {
                claim(seen, alias)?;
                for choice in &choices.0 {
                    targets.push(resolve(&choice.data)?);
                }
            }
            PoolAlias::RandomGroup { groups } => {
                let before = seen.clone();
                for group in &groups.0 {
                    let mut chosen = before.clone();
                    check_aliases(structure, &group.data, frozen, &mut chosen, targets)?;
                    seen.extend(chosen);
                }
            }
        }
    }
    Ok(())
}

fn check_jigsaw_targets(
    structure: &ResourceLocationBuf,
    mut queue: Vec<PoolId>,
    aliases: &BTreeSet<ResourceLocationBuf>,
    frozen: &FrozenStructures,
) -> Result<(), StructureFreezeError> {
    let unknown = |table, number| StructureFreezeError::UnknownNumber {
        owner: structure.clone(),
        table,
        number,
    };
    let mut visited = BTreeSet::new();
    let mut elements = Vec::new();
    while let Some(pool) = queue.pop() {
        if !visited.insert(pool) {
            continue;
        }
        let Some(pool) = frozen.pool(pool) else {
            return Err(unknown("template pool", pool.0.into()));
        };
        queue.push(pool.fallback);
        elements.clear();
        elements.extend(pool.expanded.iter().copied());
        while let Some(element) = elements.pop() {
            let template = match frozen.element(element) {
                Some(FrozenElement::Single { template, .. }) => *template,
                Some(FrozenElement::List {
                    elements: inner, ..
                }) => {
                    elements.extend(inner.iter().copied());
                    continue;
                }
                Some(FrozenElement::Feature { .. } | FrozenElement::Empty) => continue,
                None => return Err(unknown("template pool element", element.0)),
            };
            let Some(loaded) = frozen.template(template) else {
                return Err(unknown("template", template.0));
            };
            for jigsaw in loaded.manifest.jigsaws.iter().flatten() {
                if aliases.contains(&jigsaw.pool) {
                    continue;
                }
                if let Some(target) = frozen.pool_id(&jigsaw.pool) {
                    queue.push(target);
                } else {
                    return Err(StructureFreezeError::JigsawTarget {
                        owner: structure.clone(),
                        position: jigsaw.pos.map(i32::from),
                        template: loaded.name.to_string(),
                        pool: jigsaw.pool.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

fn freeze_sets<T>(
    inputs: &StructureInputs<'_, T>,
    frozen: &mut FrozenStructuresBuilder,
) -> Result<(), StructureFreezeError> {
    let mut zones = Vec::new();
    for (id, set) in inputs.sets {
        let mut entries = Vec::with_capacity(set.structures.len());
        for entry in &set.structures {
            let structure = frozen
                .tables()
                .structure_id(&entry.structure)
                .ok_or_else(|| StructureFreezeError::NamesStructure {
                    owner: id.clone(),
                    structure: entry.structure.clone(),
                })?;
            entries.push((structure, entry.weight.0));
        }
        let placement =
            FrozenPlacement::new(&set.placement).map_err(|NonPositiveSpacing(spacing)| {
                StructureFreezeError::SpacingNotPositive {
                    owner: id.clone(),
                    spacing,
                }
            })?;
        let (spreading, preferred_biomes) = match &set.placement {
            StructurePlacement::RandomSpread {
                spreading,
                spacing,
                separation,
                ..
            } => {
                if spacing.0 <= separation.0 {
                    return Err(StructureFreezeError::Spacing {
                        owner: id.clone(),
                        spacing: spacing.0,
                        separation: separation.0,
                    });
                }
                (Some(spreading), None)
            }
            StructurePlacement::ConcentricRings {
                spreading,
                preferred_biomes,
                ..
            } => (
                Some(spreading),
                Some(biome_mask(inputs.registries, preferred_biomes)?),
            ),
            StructurePlacement::DimensionOrigin {} => (None, None),
        };
        let set = frozen.add_set(FrozenSet {
            id: id.clone(),
            placement,
            exclusion: None,
            preferred_biomes,
            entries,
        })?;
        if let Some(zone) = spreading.and_then(|spreading| spreading.exclusion_zone.as_ref()) {
            zones.push((id, set, zone));
        }
    }
    for (id, set, zone) in zones {
        let other = frozen.tables().set_id(&zone.other_set).ok_or_else(|| {
            StructureFreezeError::NamesSet {
                owner: id.clone(),
                set: zone.other_set.clone(),
            }
        })?;
        frozen.exclude(set, other, zone.chunk_count.0);
    }
    check_exclusions(frozen.tables())
}

fn check_exclusions(frozen: &FrozenStructures) -> Result<(), StructureFreezeError> {
    for start in frozen.sets() {
        let mut chain = vec![&start.id];
        let mut at = start;
        while let Some(next) = at.exclusion.and_then(|(other, _)| frozen.set(other)) {
            let closed = chain.contains(&&next.id);
            chain.push(&next.id);
            if closed {
                return Err(StructureFreezeError::ExclusionCycle {
                    owner: start.id.clone(),
                    chain: chain.into_iter().map(ToString::to_string).collect(),
                });
            }
            at = next;
        }
    }
    Ok(())
}

pub fn live_sets(
    frozen: &FrozenStructures,
    biomes: &FixedBitSet,
) -> Result<Vec<(SetId, Vec<StructureId>)>, SetResolveError> {
    let mut live = Vec::new();
    for (index, set) in (0..=u16::MAX).zip(frozen.sets()) {
        let mut candidates = Vec::new();
        for &(structure, _) in &set.entries {
            let found = frozen
                .structure(structure)
                .ok_or(SetResolveError::StructureNumber {
                    number: structure.0,
                })?;
            if !found.biomes.is_disjoint(biomes) {
                if found.kind == StructureKind::Unplaced {
                    return Err(SetResolveError::StructureNotPlaced {
                        name: found.id.clone(),
                    });
                }
                candidates.push(structure);
            }
        }
        if !candidates.is_empty() {
            live.push((SetId(index), candidates));
        }
    }
    Ok(live)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SetResolveError {
    #[error("names {keys}, which is not loaded")]
    KeysNotLoaded { keys: String },
    #[error("names {keys}, which is not loaded: {reason}")]
    KeysNotResolved { keys: String, reason: ResolveError },
    #[error("names the structure numbered {number}, which is not loaded")]
    StructureNumber { number: u16 },
    #[error("names the structure {name}, which is not loaded")]
    StructureNotLoaded { name: ResourceLocationBuf },
    #[error("names the structure {name}, but the frozen tables hold no pool or template of it")]
    StructureNotPlaced { name: ResourceLocationBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum StructureFreezeError {
    #[error(transparent)]
    TableFull(#[from] TableFull),
    #[error("{owner}: names the {table} numbered {number}, which the frozen tables do not hold")]
    UnknownNumber {
        owner: ResourceLocationBuf,
        table: &'static str,
        number: u32,
    },
    #[error(transparent)]
    Resolve(#[from] SetResolveError),
    #[error("{owner}: {reason}")]
    Biomes {
        owner: ResourceLocationBuf,
        reason: SetResolveError,
    },
    #[error("{registry}: {reason}")]
    Variants {
        registry: ResourceLocationBuf,
        reason: Box<VariantFreezeError<SetResolveError>>,
    },
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error("{owner}: names the template pool {pool}, which is not loaded")]
    NamesPool {
        owner: ResourceLocationBuf,
        pool: ResourceLocationBuf,
    },
    #[error("{owner}: names the template {template}, which is not loaded")]
    NamesTemplate {
        owner: ResourceLocationBuf,
        template: ResourceLocationBuf,
    },
    #[error("{owner}: names the structure {structure}, which is not loaded")]
    NamesStructure {
        owner: ResourceLocationBuf,
        structure: ResourceLocationBuf,
    },
    #[error("{owner}: names the structure set {set}, which is not loaded")]
    NamesSet {
        owner: ResourceLocationBuf,
        set: ResourceLocationBuf,
    },
    #[error("{owner}: names the biome tag #{tag}, which is not loaded")]
    NamesBiomeTag {
        owner: ResourceLocationBuf,
        tag: String,
    },
    #[error("{pool}: a list element has no bounding box because every component is empty")]
    EmptyListElement { pool: ResourceLocationBuf },
    #[error(
        "{owner}: max_distance_from_center {distance} plus the terrain adaptation margin {margin} exceeds {max}"
    )]
    JigsawRange {
        owner: ResourceLocationBuf,
        distance: i32,
        margin: i32,
        max: i32,
    },
    #[error("{owner}: the pool alias {alias} is bound twice")]
    PoolAliasTwice {
        owner: ResourceLocationBuf,
        alias: ResourceLocationBuf,
    },
    #[error(
        "{owner}: the jigsaw at {position:?} in {template} names the template pool {pool}, which is neither loaded nor aliased"
    )]
    JigsawTarget {
        owner: ResourceLocationBuf,
        position: [i32; 3],
        template: String,
        pool: ResourceLocationBuf,
    },
    #[error("{owner}: spacing {spacing} is not positive")]
    SpacingNotPositive {
        owner: ResourceLocationBuf,
        spacing: i32,
    },
    #[error("{owner}: spacing {spacing} is not larger than separation {separation}")]
    Spacing {
        owner: ResourceLocationBuf,
        spacing: i32,
        separation: i32,
    },
    #[error("{owner}: the exclusion zones cycle: {}", chain.join(" -> "))]
    ExclusionCycle {
        owner: ResourceLocationBuf,
        chain: Vec<String>,
    },
}
