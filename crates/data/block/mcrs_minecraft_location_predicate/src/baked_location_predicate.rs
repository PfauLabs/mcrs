use fixedbitset::FixedBitSet;
use glam::DVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_key::registry_keys::Structure;
use mcrs_voxel::BlockPos;

use crate::baked_block_predicate::BakedBlockPredicate;
use crate::fluid_predicate::BakedFluidPredicate;
use crate::light_predicate::LightPredicate;
use crate::location_issue::LocationIssue;
use crate::location_predicate::{LocationPredicate, PositionBounds};
use crate::location_view::LocationView;
use crate::smoke_table::SmokeTable;

const FULL_SKY_LIGHT: u8 = 15;

#[derive(Clone, Debug, PartialEq)]
pub struct BakedLocationPredicate {
    position: PositionBounds,
    biomes: Option<FixedBitSet>,
    structures: Option<Box<[Id<Structure>]>>,
    dimension: DimensionTest,
    smokey: Option<bool>,
    light: Option<LightPredicate>,
    block: Option<BakedBlockPredicate>,
    fluid: Option<BakedFluidPredicate>,
    can_see_sky: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DimensionTest {
    Any,
    Is(Id<Dimension>),
    Unknown,
}

impl BakedLocationPredicate {
    pub fn bake<L: NameLookup>(
        predicate: &LocationPredicate,
        names: &L,
        registries: &Registries,
        definitions: &BlockDefinitions,
    ) -> Result<Self, LocationIssue> {
        let biomes = predicate
            .biomes
            .as_ref()
            .map(|set| {
                set.members(registries.tags())
                    .map(|ids| ids.iter().map(|id| id.index()).collect())
                    .ok_or(LocationIssue::UnloadedBiomeTags)
            })
            .transpose()?;
        let structures = predicate
            .structures
            .as_ref()
            .map(|set| {
                set.members(registries.tags())
                    .map(Vec::into_boxed_slice)
                    .ok_or(LocationIssue::UnloadedStructureTags)
            })
            .transpose()?;
        let dimension = match &predicate.dimension {
            None => DimensionTest::Any,
            Some(key) => {
                let dimensions = registries
                    .entries::<Dimension>()
                    .ok_or(LocationIssue::UnloadedDimensions)?;
                match dimensions.by_name(key.location()) {
                    Some(id) => DimensionTest::Is(id),
                    None => DimensionTest::Unknown,
                }
            }
        };
        let block = predicate
            .block
            .as_ref()
            .map(|block| BakedBlockPredicate::read(block.as_ref(), names, registries, definitions))
            .transpose()?;
        let fluid = predicate
            .fluid
            .as_ref()
            .map(|fluid| fluid.bake(registries))
            .transpose()?;
        Ok(Self {
            position: predicate.position,
            biomes,
            structures,
            dimension,
            smokey: predicate.smokey,
            light: predicate.light,
            block,
            fluid,
            can_see_sky: predicate.can_see_sky,
        })
    }

    #[must_use]
    pub fn matches<W: LocationView>(
        &self,
        world: &W,
        position: DVec3,
        smoke: &SmokeTable,
        block_entity: &mut NbtCompound,
    ) -> bool {
        let dimension = match self.dimension {
            DimensionTest::Any => true,
            DimensionTest::Is(id) => world.dimension() == Some(id),
            DimensionTest::Unknown => false,
        };
        if !(self.position.x.matches(position.x)
            && self.position.y.matches(position.y)
            && self.position.z.matches(position.z)
            && dimension)
        {
            return false;
        }
        if !self.reads_world() {
            return true;
        }
        let pos = BlockPos::from(position);
        if !world.is_loaded(pos) {
            return false;
        }
        self.biomes.as_ref().is_none_or(|biomes| {
            world
                .biome(pos)
                .is_some_and(|biome| biomes.contains(biome.index()))
        }) && self
            .structures
            .as_deref()
            .is_none_or(|structures| inside_any(world, pos, structures))
            && self
                .smokey
                .is_none_or(|expected| smoke.smoke(world, pos) == Some(expected))
            && self.light.is_none_or(|light| light.matches(world, pos))
            && self
                .block
                .as_ref()
                .is_none_or(|block| block.matches(world, pos, block_entity))
            && self
                .fluid
                .as_ref()
                .is_none_or(|fluid| fluid.matches(world, pos))
            && self.can_see_sky.is_none_or(|expected| {
                world
                    .sky_light(pos)
                    .is_some_and(|sky| (sky == FULL_SKY_LIGHT) == expected)
            })
    }

    fn reads_world(&self) -> bool {
        self.biomes.is_some()
            || self.structures.is_some()
            || self.smokey.is_some()
            || self.light.is_some()
            || self.block.is_some()
            || self.fluid.is_some()
            || self.can_see_sky.is_some()
    }
}

fn inside_any<W: LocationView>(world: &W, pos: BlockPos, structures: &[Id<Structure>]) -> bool {
    for &structure in structures {
        match world.inside_structure(pos, structure) {
            Some(true) => return true,
            Some(false) => {}
            None => return false,
        }
    }
    false
}
