use std::sync::LazyLock;

use mcrs_minecraft_block::definition::FluidState;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_location_predicate::{LocationView, SmokeTable};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_registry_fixtures::{corpus, test_registries};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_key::registry_keys::Structure;
use mcrs_voxel::{BlockPos, BlockStateId};

static SMOKE: LazyLock<SmokeTable> =
    LazyLock::new(|| SmokeTable::bake(test_registries(), corpus()).expect("block tags"));

pub fn smoke() -> &'static SmokeTable {
    &SMOKE
}

#[derive(Default)]
pub struct Grid {
    pub blocks: Vec<(BlockPos, BlockStateId)>,
    pub stateless: Vec<BlockPos>,
    pub fluid: Option<FluidState>,
    pub block_light: Option<u8>,
    pub sky_light: Option<u8>,
    pub sky_light_level: Option<f32>,
    pub biome: Option<Id<Biome>>,
    pub structures: Vec<Id<Structure>>,
    pub dimension: Option<Id<Dimension>>,
    pub block_entity: Option<NbtCompound>,
}

impl LocationView for Grid {
    fn block_state(&self, pos: BlockPos) -> Option<BlockStateId> {
        self.blocks
            .iter()
            .find(|(at, _)| *at == pos)
            .map(|&(_, state)| state)
    }

    fn is_loaded(&self, pos: BlockPos) -> bool {
        self.block_state(pos).is_some() || self.stateless.contains(&pos)
    }

    fn fluid_state(&self, pos: BlockPos) -> Option<FluidState> {
        self.is_loaded(pos).then(|| {
            self.fluid.unwrap_or(FluidState {
                fluid: Fluid::Empty.id(),
                level: 0,
                source: false,
            })
        })
    }

    fn block_light(&self, pos: BlockPos) -> Option<u8> {
        self.block_light.filter(|_| self.is_loaded(pos))
    }

    fn sky_light(&self, pos: BlockPos) -> Option<u8> {
        self.sky_light.filter(|_| self.is_loaded(pos))
    }

    fn sky_light_level(&self) -> Option<f32> {
        self.sky_light_level
    }

    fn biome(&self, pos: BlockPos) -> Option<Id<Biome>> {
        self.biome.filter(|_| self.is_loaded(pos))
    }

    fn inside_structure(&self, pos: BlockPos, structure: Id<Structure>) -> Option<bool> {
        self.is_loaded(pos)
            .then(|| self.structures.contains(&structure))
    }

    fn dimension(&self) -> Option<Id<Dimension>> {
        self.dimension
    }

    fn block_entity_data(&self, pos: BlockPos, data: &mut NbtCompound) -> bool {
        match (&self.block_entity, self.is_loaded(pos)) {
            (Some(saved), true) => {
                data.merge(saved);
                true
            }
            _ => false,
        }
    }
}
