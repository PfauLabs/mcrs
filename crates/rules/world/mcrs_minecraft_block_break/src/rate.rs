#[cfg(feature = "attributes")]
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
#[cfg(feature = "attributes")]
use mcrs_minecraft_entity_attribute::AttributeInstances;

#[must_use]
pub fn rate(hardness: f32, miner: &Miner) -> f32 {
    if !hardness.is_finite() || hardness < 0.0 {
        return 0.0;
    }
    if hardness == 0.0 {
        return 1.0;
    }
    let mut speed = miner.item_speed;
    if speed > 1.0 {
        speed += miner.mining_efficiency;
    }
    speed *= miner.block_break_speed;
    if miner.eyes_in_water {
        speed *= miner.submerged_mining_speed;
    }
    if !miner.on_ground {
        speed /= 5.0;
    }
    if speed.is_nan() || speed <= 0.0 {
        return 0.0;
    }
    if speed.is_infinite() {
        return 1.0;
    }
    let harvest = if miner.harvests { 30.0 } else { 100.0 };
    speed / hardness / harvest
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Miner {
    pub item_speed: f32,
    pub harvests: bool,
    pub mining_efficiency: f32,
    pub block_break_speed: f32,
    pub submerged_mining_speed: f32,
    pub on_ground: bool,
    pub eyes_in_water: bool,
}

impl Miner {
    pub const DEFAULT: Self = Self {
        item_speed: 1.0,
        harvests: false,
        mining_efficiency: 0.0,
        block_break_speed: 1.0,
        submerged_mining_speed: 0.2,
        on_ground: true,
        eyes_in_water: false,
    };

    #[cfg(feature = "attributes")]
    #[must_use]
    pub fn with_attributes(attributes: Option<&AttributeInstances>) -> Self {
        let value = |attribute, missing| {
            attributes
                .and_then(|attributes| attributes.value(attribute))
                .map_or(missing, |value| value as f32)
        };
        Self {
            mining_efficiency: value(Attribute::MiningEfficiency, Self::DEFAULT.mining_efficiency),
            block_break_speed: value(Attribute::BlockBreakSpeed, Self::DEFAULT.block_break_speed),
            submerged_mining_speed: value(
                Attribute::SubmergedMiningSpeed,
                Self::DEFAULT.submerged_mining_speed,
            ),
            ..Self::DEFAULT
        }
    }
}

impl Default for Miner {
    fn default() -> Self {
        Self::DEFAULT
    }
}
