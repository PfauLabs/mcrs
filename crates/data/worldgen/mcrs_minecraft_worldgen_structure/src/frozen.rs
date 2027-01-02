use mcrs_minecraft_biome::DecorationStep;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_structure_piece::piece::{LiquidSettings, OceanTemperature};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use super::{JigsawConfig, MineshaftType, RuinedPortalSetup, TerrainAdaptation};
use crate::placement::FrozenPlacement;
use crate::spawn_condition::VariantTables;
use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_value_provider::HeightProvider;
use mcrs_minecraft_worldgen_feature::placer::BiomeMask;
use mcrs_minecraft_worldgen_feature::proto::{PlacedFeature, ProcessorList};
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_minecraft_worldgen_feature::template::{FrozenTemplate, TemplateManifest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SetId(pub u16);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StructureId(pub u16);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PoolId(pub u16);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElementId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TemplateId(pub u32);

pub struct FrozenSet {
    pub id: ResourceLocationBuf,
    pub placement: FrozenPlacement,
    pub exclusion: Option<(SetId, i32)>,
    pub preferred_biomes: Option<BiomeMask>,
    pub entries: Vec<(StructureId, i32)>,
}

pub struct FrozenStructure {
    pub id: ResourceLocationBuf,
    pub step: DecorationStep,
    pub step_index: u32,
    pub adaptation: TerrainAdaptation,
    pub biomes: BiomeMask,
    pub kind: StructureKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StructureKind {
    Jigsaw {
        start_pool: PoolId,
        config: JigsawConfig,
    },
    BuriedTreasure,
    DesertPyramid,
    EndCity,
    Fortress,
    Igloo,
    JungleTemple,
    Mineshaft {
        mineshaft_type: MineshaftType,
        blocking: BiomeMask,
    },
    NetherFossil {
        height: HeightProvider,
        templates: Vec<TemplateId>,
    },
    OceanMonument {
        surrounding: BiomeMask,
    },
    OceanRuin(OceanRuinConfig),
    RuinedPortal {
        setups: Vec<RuinedPortalSetup>,
        portals: Vec<TemplateId>,
        giant_portals: Vec<TemplateId>,
    },
    Shipwreck {
        is_beached: bool,
        templates: Vec<TemplateId>,
    },
    Stronghold,
    SwampHut,
    WoodlandMansion,
    Unplaced,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OceanRuinConfig {
    pub biome_temp: OceanTemperature,
    pub large_probability: f32,
    pub cluster_probability: f32,
    pub frequent_drowned: BiomeMask,
}

pub struct FrozenPool {
    pub id: ResourceLocationBuf,
    pub fallback: PoolId,
    pub expanded: Vec<ElementId>,
    pub max_size: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FrozenElement {
    Single {
        template: TemplateId,
        legacy: bool,
        processors: Holder<ProcessorList>,
        projection: Projection,
        liquid_settings: Option<LiquidSettings>,
    },
    List {
        elements: Vec<ElementId>,
        projection: Projection,
    },
    Feature {
        feature: Holder<PlacedFeature>,
        projection: Projection,
    },
    Empty,
}

impl FrozenElement {
    pub(crate) fn projection(&self) -> Option<Projection> {
        match self {
            FrozenElement::Single { projection, .. }
            | FrozenElement::List { projection, .. }
            | FrozenElement::Feature { projection, .. } => Some(*projection),
            FrozenElement::Empty => None,
        }
    }
}

pub struct LoadedTemplate {
    pub name: ResourceLocationBuf,
    pub template: Arc<FrozenTemplate>,
    pub manifest: Arc<TemplateManifest>,
}

#[derive(Default)]
pub struct FrozenStructures {
    sets: Vec<FrozenSet>,
    structures: Vec<FrozenStructure>,
    pools: Vec<FrozenPool>,
    elements: Vec<FrozenElement>,
    templates: Vec<LoadedTemplate>,
    set_ids: BTreeMap<ResourceLocationBuf, SetId>,
    structure_ids: BTreeMap<ResourceLocationBuf, StructureId>,
    pool_ids: BTreeMap<ResourceLocationBuf, PoolId>,
    template_ids: hashbrown::HashMap<ResourceLocationBuf, TemplateId>,
    variants: VariantTables,
}

impl FrozenStructures {
    pub fn sets(&self) -> &[FrozenSet] {
        &self.sets
    }

    pub fn structures(&self) -> &[FrozenStructure] {
        &self.structures
    }

    pub fn pools(&self) -> &[FrozenPool] {
        &self.pools
    }

    pub fn elements(&self) -> &[FrozenElement] {
        &self.elements
    }

    pub fn templates(&self) -> &[LoadedTemplate] {
        &self.templates
    }

    pub fn variants(&self) -> &VariantTables {
        &self.variants
    }

    pub fn set(&self, id: SetId) -> Option<&FrozenSet> {
        self.sets.get(usize::from(id.0))
    }

    pub fn structure(&self, id: StructureId) -> Option<&FrozenStructure> {
        self.structures.get(usize::from(id.0))
    }

    pub fn pool(&self, id: PoolId) -> Option<&FrozenPool> {
        self.pools.get(usize::from(id.0))
    }

    pub fn element(&self, id: ElementId) -> Option<&FrozenElement> {
        self.elements.get(id.0 as usize)
    }

    pub fn template(&self, id: TemplateId) -> Option<&LoadedTemplate> {
        self.templates.get(id.0 as usize)
    }

    pub fn manifest(&self, id: TemplateId) -> Option<&TemplateManifest> {
        self.template(id).map(|loaded| loaded.manifest.as_ref())
    }

    pub fn set_id(&self, name: &ResourceLocationBuf) -> Option<SetId> {
        self.set_ids.get(name).copied()
    }

    pub fn structure_id(&self, name: &ResourceLocationBuf) -> Option<StructureId> {
        self.structure_ids.get(name).copied()
    }

    pub fn pool_id(&self, name: &ResourceLocationBuf) -> Option<PoolId> {
        self.pool_ids.get(name).copied()
    }

    pub fn template_id(&self, name: ResourceLocation<'_>) -> Option<TemplateId> {
        self.template_ids.get(&name).copied()
    }

    pub fn sized_template(&self, name: ResourceLocation<'_>) -> Option<(TemplateId, [u16; 3])> {
        let id = self.template_id(name)?;
        Some((id, self.manifest(id)?.size))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the {0} table is full")]
pub struct TableFull(pub &'static str);

#[derive(Default)]
pub struct FrozenStructuresBuilder {
    tables: FrozenStructures,
}

impl FrozenStructuresBuilder {
    pub fn tables(&self) -> &FrozenStructures {
        &self.tables
    }

    pub fn add_template(
        &mut self,
        name: ResourceLocationBuf,
        template: FrozenTemplate,
        manifest: TemplateManifest,
    ) -> Result<TemplateId, TableFull> {
        let id = TemplateId(next(&self.tables.templates, "template")?);
        self.tables.template_ids.insert(name.clone(), id);
        self.tables.templates.push(LoadedTemplate {
            name,
            template: Arc::new(template),
            manifest: Arc::new(manifest),
        });
        Ok(id)
    }

    pub fn add_element(&mut self, element: FrozenElement) -> Result<ElementId, TableFull> {
        let id = ElementId(next(&self.tables.elements, "template pool element")?);
        self.tables.elements.push(element);
        Ok(id)
    }

    pub fn declare_pool(&mut self, name: &ResourceLocationBuf) -> Result<PoolId, TableFull> {
        let id = PoolId(next(&self.tables.pools, "template pool")?);
        self.tables.pool_ids.insert(name.clone(), id);
        self.tables.pools.push(FrozenPool {
            id: name.clone(),
            fallback: id,
            expanded: Vec::new(),
            max_size: 0,
        });
        Ok(id)
    }

    pub fn fill_pool(
        &mut self,
        id: PoolId,
        fallback: PoolId,
        expanded: Vec<ElementId>,
        max_size: i32,
    ) {
        if let Some(pool) = self.tables.pools.get_mut(usize::from(id.0)) {
            pool.fallback = fallback;
            pool.expanded = expanded;
            pool.max_size = max_size;
        }
    }

    pub fn add_structure(&mut self, structure: FrozenStructure) -> Result<StructureId, TableFull> {
        let id = StructureId(next(&self.tables.structures, "structure")?);
        self.tables.structure_ids.insert(structure.id.clone(), id);
        self.tables.structures.push(structure);
        Ok(id)
    }

    pub fn add_set(&mut self, set: FrozenSet) -> Result<SetId, TableFull> {
        let id = SetId(next(&self.tables.sets, "structure set")?);
        self.tables.set_ids.insert(set.id.clone(), id);
        self.tables.sets.push(set);
        Ok(id)
    }

    pub fn exclude(&mut self, id: SetId, other: SetId, chunk_count: i32) {
        if let Some(set) = self.tables.sets.get_mut(usize::from(id.0)) {
            set.exclusion = Some((other, chunk_count));
        }
    }

    #[must_use]
    pub fn build(self, variants: VariantTables) -> FrozenStructures {
        FrozenStructures {
            variants,
            ..self.tables
        }
    }
}

fn next<T, N: TryFrom<usize>>(table: &[T], name: &'static str) -> Result<N, TableFull> {
    N::try_from(table.len()).map_err(|_| TableFull(name))
}

#[derive(Clone, Default)]
pub struct DimensionStructureTables {
    pub frozen: Arc<FrozenStructures>,
    pub live: Vec<(SetId, Vec<StructureId>)>,
}

impl DimensionStructureTables {
    #[must_use]
    pub fn places_in(&self, steps: &Range<usize>) -> bool {
        self.live.iter().any(|(_, structures)| {
            structures.iter().any(|id| {
                self.frozen
                    .structure(*id)
                    .is_some_and(|structure| steps.contains(&(structure.step as usize)))
            })
        })
    }

    pub fn adapted(&self) -> impl Iterator<Item = &FrozenStructure> {
        self.live
            .iter()
            .flat_map(|(_, structures)| structures.iter())
            .filter_map(|id| self.frozen.structure(*id))
            .filter(|structure| structure.adaptation != TerrainAdaptation::None)
    }
}
