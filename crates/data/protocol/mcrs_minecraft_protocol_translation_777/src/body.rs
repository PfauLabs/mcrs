use alloc::string::ToString;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::{
    FieldRule, KeyPreference, ListSounds, NbtRules, Place, Refused, SoundIdKey, SoundRule,
    TypedData, ValueRule, child_mut, same_key,
};

const FLUIDS: &str = "fluids";

pub(crate) static NBT_RULES: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_26_3),
    keys: &crate::data::KEY_SUBSTITUTES,
    conversions: &CONVERSIONS,
    fields: &[FieldRule {
        holds: |key| key == FLUIDS,
        convert: fluid_predicate,
    }],
    blocks: &crate::data::BLOCK_RULES,
    prefer: &[KeyPreference {
        field: Some("type"),
        registry: "minecraft:particle_type",
        listed: false,
    }],
    sound: Some(SoundRule {
        degraded: 0,
        lists: ListSounds::AnyDirectsAll,
        sound_id: SoundIdKey::Skip,
    }),
    typed: TypedData::Walked,
    ..NbtRules::EMPTY
};

static CONVERSIONS: [ValueRule; 3] = [
    ValueRule {
        place: Place::Sound,
        convert: empty_sound,
    },
    ValueRule {
        place: Place::Component(DataComponentType::Consumable),
        convert: |hop, value| sounds(hop, value, &[("sound", "minecraft:entity.generic.eat")]),
    },
    ValueRule {
        place: Place::Component(DataComponentType::Equippable),
        convert: |hop, value| {
            let defaults = [
                ("equip_sound", "minecraft:item.armor.equip_generic"),
                ("shearing_sound", "minecraft:item.shears.snip"),
            ];
            sounds(hop, value, &defaults)
        },
    },
];

fn sounds(hop: Direction, value: &mut NbtTag, defaults: &[(&str, &str)]) -> Result<u64, Refused> {
    let NbtTag::Compound(compound) = value else {
        return Ok(0);
    };
    for &(field, default) in defaults {
        match hop {
            Direction::Down if compound.get(field).is_none() => {
                compound.put_string(field, EMPTY_SOUND.to_string());
            }
            Direction::Up
                if compound
                    .get_string(field)
                    .is_some_and(|sound| same_key(EMPTY_SOUND, sound)) =>
            {
                compound.child_tags.retain(|(key, _)| key != field);
            }
            Direction::Up if compound.get(field).is_none() => {
                compound.put_string(field, default.to_string());
            }
            Direction::Down | Direction::Up => {}
        }
    }
    Ok(0)
}

fn empty_sound(hop: Direction, value: &mut NbtTag) -> Result<u64, Refused> {
    let empty = matches!(value, NbtTag::String(sound) if same_key(EMPTY_SOUND, sound));
    if hop == Direction::Down || !empty {
        return Ok(0);
    }
    let mut direct = NbtCompound::new();
    direct.put_string(SOUND_ID, EMPTY_SOUND.to_string());
    *value = NbtTag::Compound(direct);
    Ok(0)
}

const SOUND_ID: &str = "sound_id";

pub(crate) const EMPTY_SOUND: &str = "minecraft:intentionally_empty";

struct FluidFlow {
    still: &'static str,
    flowing: &'static str,
}

const FLOWING_FLUIDS: [FluidFlow; 2] = [
    FluidFlow {
        still: "minecraft:water",
        flowing: "minecraft:flowing_water",
    },
    FluidFlow {
        still: "minecraft:lava",
        flowing: "minecraft:flowing_lava",
    },
];

fn fluid_predicate(hop: Direction, compound: &mut NbtCompound) -> u64 {
    if hop == Direction::Down {
        flowing_fluids(compound);
    }
    0
}

fn flowing_fluids(compound: &mut NbtCompound) {
    if compound.get(FLUIDS).is_none() {
        return;
    }
    let Some(NbtTag::Compound(state)) = child_mut(compound, "state") else {
        return;
    };
    let Some(still) =
        state
            .child_tags
            .iter()
            .find_map(|(key, value)| match value.extract_string() {
                Some("true") if key == "source" => Some(true),
                Some("false") if key == "source" => Some(false),
                _ => None,
            })
    else {
        return;
    };
    state.child_tags.retain(|(key, _)| key != "source");
    if state.is_empty() {
        compound.child_tags.retain(|(key, _)| key != "state");
    }
    if still {
        return;
    }
    match child_mut(compound, FLUIDS) {
        Some(NbtTag::String(key)) => flow(key),
        Some(NbtTag::List(keys)) => {
            for key in keys {
                if let NbtTag::String(key) = key {
                    flow(key);
                }
            }
        }
        _ => {}
    }
}

fn flow(key: &mut String) {
    if let Some(fluid) = FLOWING_FLUIDS.iter().find(|fluid| key == fluid.still) {
        *key = fluid.flowing.to_string();
    }
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    NBT_RULES.body(Direction::Down, tag)
}
