use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_world_preset::chunk_generator::GeneratorSettings;
use mcrs_minecraft_worldgen_column::{ColumnDraft, ColumnGenerator, PlanInputs, UnknownName};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};
use serde::{Deserialize, Serialize};

/// The height of the top block of an island.
pub(crate) const TOP: i32 = 64;

/// The settings are the generator: a preset, a pack and a save hold this value.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SkyIsland {
    pub(crate) radius: u8,
    pub(crate) ground: ResourceLocationBuf,
}

impl SkyIsland {
    pub(crate) fn of_radius(radius: u8) -> Self {
        Self {
            radius,
            ground: rl!("minecraft:grass_block").to_buf(),
        }
    }
}

/// The plan holds the ids, so that a column looks up no name.
pub(crate) struct IslandPlan {
    radius: i32,
    ground: BlockStateId,
}

impl GeneratorSettings for SkyIsland {
    const TYPE: ResourceLocation<'static> = rl!("example:sky_island");
}

impl ColumnGenerator for SkyIsland {
    type Plan = IslandPlan;
    type Error = UnknownName;

    fn plan(&self, inputs: &PlanInputs<'_>) -> Result<IslandPlan, UnknownName> {
        Ok(IslandPlan {
            radius: i32::from(self.radius),
            ground: inputs.block(self.ground.as_location())?,
        })
    }

    fn column(plan: &IslandPlan, at: ColumnPos, out: &mut ColumnDraft) {
        let far = plan.radius.saturating_add(16);
        let corner = BlockPos::new(at.x << 4, TOP, at.z << 4);
        if corner.x.abs() > far || corner.z.abs() > far {
            return;
        }
        for x in corner.x..corner.x + 16 {
            for z in corner.z..corner.z + 16 {
                // The lower half of a ball: the island is flat above and round below.
                let depth = plan.radius * plan.radius - x * x - z * z;
                for y in (0..=plan.radius).take_while(|y| y * y <= depth) {
                    out.set_block(BlockPos::new(x, TOP - y, z), plan.ground);
                }
            }
        }
    }
}
