use alloc::string::ToString;

use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_translation_core::TranslateError;

use crate::climate::{
    ATTRIBUTES, BooleanAttribute, FloatAttribute, Layers, SKYBOX, SKYBOX_END, Shape,
    WholeAttribute, explodes,
};

const HAS_FIXED_TIME: &str = "has_fixed_time";
const CARDINAL_LIGHT: &str = "cardinal_light";
const TIMELINES: &str = "timelines";
const REMOVED_FIELDS: [&str; 5] = [
    HAS_FIXED_TIME,
    SKYBOX,
    CARDINAL_LIGHT,
    ATTRIBUTES,
    TIMELINES,
];

const SKYBOX_OVERWORLD: &str = "overworld";
const SKYBOX_NONE: &str = "none";
const CARDINAL_NETHER: &str = "nether";

const OVERWORLD: &str = "minecraft:overworld";
const THE_NETHER: &str = "minecraft:the_nether";
const THE_END: &str = "minecraft:the_end";
const NETHER_FIXED_TIME: i64 = 18000;
const OTHER_FIXED_TIME: i64 = 6000;

const WATER_EVAPORATES: BooleanAttribute = BooleanAttribute {
    key: "minecraft:gameplay/water_evaporates",
    default: false,
};
const BED_RULE: WholeAttribute = WholeAttribute {
    key: "minecraft:gameplay/bed_rule",
    shape: Shape::BedRule,
};
const RESPAWN_ANCHOR_WORKS: BooleanAttribute = BooleanAttribute {
    key: "minecraft:gameplay/respawn_anchor_works",
    default: false,
};
const PIGLINS_ZOMBIFY: BooleanAttribute = BooleanAttribute {
    key: "minecraft:gameplay/piglins_zombify",
    default: true,
};
const CAN_START_RAID: BooleanAttribute = BooleanAttribute {
    key: "minecraft:gameplay/can_start_raid",
    default: true,
};
const CLOUD_HEIGHT: FloatAttribute = FloatAttribute {
    key: "minecraft:visual/cloud_height",
    default: 192.33,
    range: None,
};

pub(crate) const READ: [&str; 6] = [
    WATER_EVAPORATES.key,
    BED_RULE.key,
    RESPAWN_ANCHOR_WORKS.key,
    PIGLINS_ZOMBIFY.key,
    CAN_START_RAID.key,
    CLOUD_HEIGHT.key,
];

struct Vanilla {
    key: &'static str,
    bed_works: bool,
    respawn_anchor_works: bool,
    has_raids: bool,
}

const VANILLA: [Vanilla; 4] = [
    Vanilla {
        key: OVERWORLD,
        bed_works: true,
        respawn_anchor_works: false,
        has_raids: true,
    },
    Vanilla {
        key: "minecraft:overworld_caves",
        bed_works: true,
        respawn_anchor_works: false,
        has_raids: true,
    },
    Vanilla {
        key: THE_NETHER,
        bed_works: false,
        respawn_anchor_works: true,
        has_raids: false,
    },
    Vanilla {
        key: THE_END,
        bed_works: false,
        respawn_anchor_works: false,
        has_raids: true,
    },
];

pub(crate) fn down(key: &str, body: &mut NbtTag) -> Result<u64, TranslateError> {
    let NbtTag::Compound(root) = body else {
        return Ok(0);
    };
    let layers = Layers {
        dimension: root.get_compound(ATTRIBUTES),
        biome: None,
    };
    let skybox = root
        .get_string(SKYBOX)
        .unwrap_or(SKYBOX_OVERWORLD)
        .to_string();
    let nether_light = root.get_string(CARDINAL_LIGHT) == Some(CARDINAL_NETHER);
    let fixed_time = root
        .get_byte(HAS_FIXED_TIME)
        .is_some_and(|fixed| fixed != 0);
    let effects = match skybox.as_str() {
        SKYBOX_END => THE_END,
        SKYBOX_NONE if nether_light => THE_NETHER,
        _ => OVERWORLD,
    };
    let vanilla = VANILLA.iter().find(|row| row.key == key);
    let listed = |attribute: &str| {
        layers
            .dimension
            .is_some_and(|map| map.get(attribute).is_some())
    };
    let bed_rule = layers.whole(BED_RULE)?;
    let bed_works = match (listed(BED_RULE.key), vanilla) {
        (false, Some(row)) => row.bed_works,
        _ => !bed_rule.is_some_and(explodes),
    };
    let respawn_anchor = layers.boolean(RESPAWN_ANCHOR_WORKS)?;
    let respawn_anchor_works = match (listed(RESPAWN_ANCHOR_WORKS.key), vanilla) {
        (false, Some(row)) => row.respawn_anchor_works,
        _ => respawn_anchor,
    };
    let can_start_raid = layers.boolean(CAN_START_RAID)?;
    let has_raids = match (listed(CAN_START_RAID.key), vanilla) {
        (false, Some(row)) => row.has_raids,
        _ => can_start_raid,
    };
    let ultrawarm = layers.boolean(WATER_EVAPORATES)?;
    let piglin_safe = !layers.boolean(PIGLINS_ZOMBIFY)?;
    let cloud_height = floor(layers.float(CLOUD_HEIGHT)?);
    let pruned = layers.dimension.map_or(0, |map| {
        map.child_tags
            .iter()
            .filter(|(attribute, _)| !read(attribute))
            .count()
    });
    root.child_tags
        .retain(|(name, _)| !REMOVED_FIELDS.contains(&name.as_str()));
    if fixed_time {
        let time = if effects == THE_NETHER {
            NETHER_FIXED_TIME
        } else {
            OTHER_FIXED_TIME
        };
        root.put_long("fixed_time", time);
    }
    root.put_bool("ultrawarm", ultrawarm);
    root.put_bool("natural", skybox == SKYBOX_OVERWORLD);
    root.put_bool("bed_works", bed_works);
    root.put_bool("respawn_anchor_works", respawn_anchor_works);
    root.put_bool("piglin_safe", piglin_safe);
    root.put_bool("has_raids", has_raids);
    root.put_string("effects", effects.to_string());
    if skybox == SKYBOX_OVERWORLD {
        root.put_int("cloud_height", cloud_height);
    }
    Ok(u64::try_from(pruned).unwrap_or(u64::MAX))
}

fn read(attribute: &str) -> bool {
    READ.contains(&attribute) || crate::biome::READ.contains(&attribute)
}

fn floor(value: f32) -> i32 {
    let truncated = value as i32;
    if (truncated as f32) > value {
        truncated.saturating_sub(1)
    } else {
        truncated
    }
}
