use mcrs_minecraft_core::RelativeFlags;
use mcrs_voxel::BlockStateId;

use crate::TestBlocks;
use mcrs_minecraft_player_motion_state::Teleport;

pub fn teleport_of(teleport: &mcrs_minecraft_client_ticks::Teleport) -> Result<Teleport, String> {
    let relative = i32::try_from(teleport.relative).map_err(|error| error.to_string())?;
    Ok(Teleport {
        position: teleport.position.into(),
        velocity: teleport.velocity.into(),
        look: teleport.rotation,
        relative: RelativeFlags::from_bits_truncate(relative),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestStateError {
    Unmapped(String),
}

impl core::fmt::Display for TestStateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unmapped(state) => write!(f, "the test table has no state for {state}"),
        }
    }
}

impl From<TestStateError> for String {
    fn from(error: TestStateError) -> Self {
        error.to_string()
    }
}

pub fn test_state(blocks: &TestBlocks, state: &str) -> Result<BlockStateId, TestStateError> {
    let (block, properties) = state.split_once('[').unwrap_or((state, ""));
    let has = |property: &str| properties.contains(property);
    Ok(match block {
        "minecraft:air" => BlockStateId::AIR,
        "minecraft:stone" => blocks.stone,
        "minecraft:ice" => blocks.ice,
        "minecraft:slime_block" => blocks.slime,
        "minecraft:soul_sand" => blocks.soul_sand,
        "minecraft:honey_block" => blocks.honey,
        "minecraft:cobweb" => blocks.cobweb,
        "minecraft:sweet_berry_bush" => blocks.sweet_berry_bush,
        "minecraft:powder_snow" => blocks.powder_snow,
        "minecraft:water" => blocks.water,
        _ if block.ends_with("_slab") && has("type=bottom") => blocks.bottom_slab,
        _ if block.ends_with("_slab") && has("type=top") => blocks.top_slab,
        _ if block.ends_with("_carpet") => blocks.carpet,
        _ => return Err(TestStateError::Unmapped(state.to_owned())),
    })
}
