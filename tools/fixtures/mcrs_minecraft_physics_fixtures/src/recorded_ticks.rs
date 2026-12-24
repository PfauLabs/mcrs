use mcrs_minecraft_attribute_key::AttributeModifier;
use mcrs_minecraft_attribute_key::Modifier;
use mcrs_minecraft_attribute_key::ValueRange;
use mcrs_minecraft_attribute_key::fold;
use mcrs_minecraft_core::RelativeFlags;
use mcrs_voxel::BlockStateId;

use crate::TestBlocks;
use crate::movement_speeds::movement_speeds;
use mcrs_minecraft_motion_state::MotionEffects;
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_player_motion_state::SneakingSpeed;
use mcrs_minecraft_player_motion_state::SprintSpeed;
use mcrs_minecraft_player_motion_state::Teleport;
use mcrs_minecraft_player_motion_state::WalkingSpeed;

const MOVEMENT_SPEED_RANGE: ValueRange = ValueRange {
    min: 0.0,
    max: 1024.0,
};

pub fn teleport_of(teleport: &mcrs_minecraft_client_ticks::Teleport) -> Result<Teleport, String> {
    let relative = i32::try_from(teleport.relative).map_err(|error| error.to_string())?;
    Ok(Teleport {
        position: teleport.position.into(),
        velocity: teleport.velocity.into(),
        yaw: teleport.rotation.yaw,
        pitch: teleport.rotation.pitch,
        relative: RelativeFlags::from_bits_truncate(relative),
    })
}

pub fn set_attribute<'a, I>(state: &mut PlayerState, name: &str, base: f64, modifiers: I)
where
    I: IntoIterator<Item = AttributeModifier<'a>>,
    I::IntoIter: Clone,
{
    if name == "minecraft:movement_speed" {
        let speeds = movement_speeds(base, modifiers, MOVEMENT_SPEED_RANGE);
        state.walking_speed = WalkingSpeed(speeds.walking);
        state.sprint_speed = SprintSpeed(speeds.sprinting);
        return;
    }
    let value = fold(base, modifiers.into_iter().map(Modifier::from));
    if name == "minecraft:sneaking_speed" {
        state.sneaking_speed = SneakingSpeed(value);
        return;
    }
    let attributes = &mut state.attributes;
    let field = match name {
        "minecraft:gravity" => &mut attributes.gravity,
        "minecraft:step_height" => &mut attributes.step_height,
        "minecraft:jump_strength" => &mut attributes.jump_strength,
        "minecraft:scale" => &mut attributes.scale,
        "minecraft:movement_efficiency" => &mut attributes.movement_efficiency,
        "minecraft:bounciness" => &mut attributes.bounciness,
        "minecraft:friction_modifier" => &mut attributes.friction_modifier,
        "minecraft:air_drag_modifier" => &mut attributes.air_drag_modifier,
        _ => return,
    };
    *field = value;
}

pub fn set_effect(effects: &mut MotionEffects, name: &str, level: Option<u8>) {
    match name {
        "minecraft:slow_falling" => effects.slow_falling = level.is_some(),
        "minecraft:levitation" => effects.levitation = level,
        "minecraft:jump_boost" => effects.jump_boost = level,
        "minecraft:weaving" => effects.weaving = level.is_some(),
        "minecraft:blindness" => effects.blindness = level.is_some(),
        _ => {}
    }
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
