use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol::nbt::WireString;
use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_minecraft_protocol_translation_rules::{AddedTag, Handled, Side, TextForm};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_resource::rl;

use crate::state::State;

use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_protocol_translation_core::Direction;

use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_core::decode_registry_data;
use mcrs_minecraft_protocol_translation_core::{Frame, Records, SessionState, put_raw};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::same_key;
use mcrs_minecraft_protocol_translation_rules::{
    CompoundWalk, Ctx, KeySubstitute, KeyWalk, ListSounds, NbtConversion, NbtRules, ObjectContent,
    Outcome, Place, RegistryEntry, SoundIdKey, SoundRule, Step, child_mut, source_only_component,
};
use mcrs_minecraft_protocol_translation_rules::{insert_packet, no_before, translate_registry};

const FLUIDS: &str = "fluids";

pub(crate) static HOVERS: NbtRules = NbtRules {
    layouts: LayoutPair::above(PROTOCOL_26_3),
    down_source: Side::Older,
    keys: &crate::data::KEY_SUBSTITUTES,
    texts: TextForm::Nbt,
    finish: None,
    conversions: &CONVERSIONS,
    uuid: None,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
    blocks: &crate::data::BLOCK_RULES,
    renames: &[],
    key_renames: &[],
    reads: read_names,
};

static CONVERSIONS: [NbtConversion; 6] = [
    NbtConversion {
        place: Place::Sound,
        convert: empty_sound,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::EntityData),
        convert: by_value,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::BlockEntityData),
        convert: by_value,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Bees),
        convert: by_value,
    },
    NbtConversion {
        place: Place::Component(DataComponentType::Consumable),
        convert: |hop, value| sounds(hop, value, &[("sound", "minecraft:entity.generic.eat")]),
    },
    NbtConversion {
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

fn sounds(hop: Direction, value: &mut NbtTag, defaults: &[(&str, &str)]) -> Step {
    let NbtTag::Compound(compound) = value else {
        return Step::Kept;
    };
    let mut changed = false;
    for &(field, default) in defaults {
        match hop {
            Direction::Down if compound.get(field).is_none() => {
                compound.put_string(field, EMPTY_SOUND.to_string());
                changed = true;
            }
            Direction::Up
                if compound
                    .get_string(field)
                    .is_some_and(|sound| same_key(EMPTY_SOUND, sound)) =>
            {
                compound.child_tags.retain(|(key, _)| key != field);
                changed = true;
            }
            Direction::Up if compound.get(field).is_none() => {
                compound.put_string(field, default.to_string());
                changed = true;
            }
            Direction::Down | Direction::Up => {}
        }
    }
    if changed {
        Step::Changed { lost: 0 }
    } else {
        Step::Kept
    }
}

fn by_value(hop: Direction, value: &mut NbtTag) -> Step {
    match hop {
        Direction::Up => HOVERS.up_step(value),
        Direction::Down => Step::Changed { lost: saved(value) },
    }
}

fn empty_sound(hop: Direction, value: &mut NbtTag) -> Step {
    let empty = matches!(value, NbtTag::String(sound) if same_key(EMPTY_SOUND, sound));
    if hop == Direction::Down || !empty {
        return Step::Kept;
    }
    let mut direct = NbtCompound::new();
    direct.put_string(SOUND_ID, EMPTY_SOUND.to_string());
    *value = NbtTag::Compound(direct);
    Step::Changed { lost: 0 }
}

const SOUND_ID: &str = "sound_id";

const TYPE: &str = "type";

const PARTICLE_TYPE: &str = "minecraft:particle_type";

const EMPTY_SOUND: &str = "minecraft:intentionally_empty";

const ENTITY_TYPE: &str = "minecraft:entity_type";

struct SoundFirst {
    variant: &'static str,
    sound_variant: &'static str,
}

const SOUND_FIRST: [SoundFirst; 2] = [
    SoundFirst {
        variant: "minecraft:cow_variant",
        sound_variant: "minecraft:cow_sound_variant",
    },
    SoundFirst {
        variant: "minecraft:chicken_variant",
        sound_variant: "minecraft:chicken_sound_variant",
    },
];

struct SoundForm {
    registry: &'static str,
    groups: &'static [&'static str],
    fields: &'static [&'static str],
}

const AGE_GROUPS: &[&str] = &["adult_sounds", "baby_sounds"];

const SOUND_FORMS: [SoundForm; 6] = [
    SoundForm {
        registry: "minecraft:cat_sound_variant",
        groups: AGE_GROUPS,
        fields: &[
            "ambient_sound",
            "beg_for_food_sound",
            "death_sound",
            "eat_sound",
            "hiss_sound",
            "hurt_sound",
            "purr_sound",
            "purreow_sound",
            "stray_ambient_sound",
        ],
    },
    SoundForm {
        registry: "minecraft:chicken_sound_variant",
        groups: AGE_GROUPS,
        fields: &["ambient_sound", "death_sound", "hurt_sound", "step_sound"],
    },
    SoundForm {
        registry: "minecraft:cow_sound_variant",
        groups: &[],
        fields: &["ambient_sound", "death_sound", "hurt_sound", "step_sound"],
    },
    SoundForm {
        registry: "minecraft:pig_sound_variant",
        groups: AGE_GROUPS,
        fields: &[
            "ambient_sound",
            "death_sound",
            "eat_sound",
            "hurt_sound",
            "step_sound",
        ],
    },
    SoundForm {
        registry: "minecraft:wolf_sound_variant",
        groups: AGE_GROUPS,
        fields: &[
            "ambient_sound",
            "death_sound",
            "growl_sound",
            "hurt_sound",
            "pant_sound",
            "step_sound",
            "whine_sound",
        ],
    },
    SoundForm {
        registry: "minecraft:sulfur_cube_archetype",
        groups: &["sound_settings"],
        fields: &["hit_sound", "push_sound"],
    },
];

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

pub(crate) const ADDED_TAGS: [AddedTag; 2] = [
    AddedTag {
        registry: ENTITY_TYPE,
        name: rl!("minecraft:freeze_immune_entity_types"),
        sources: &["minecraft:immune_to_freezing"],
    },
    AddedTag {
        registry: ENTITY_TYPE,
        name: rl!("minecraft:ignores_poison_and_regen"),
        sources: &[
            "minecraft:immune_to_poison",
            "minecraft:immune_to_regeneration",
        ],
    },
];

pub(crate) fn release_held(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    if frame.id != clientbound_v778::configuration_clientbound::REGISTRY_DATA {
        release(&mut c.state.held, None, &mut c.out)?;
    }
    Ok(Handled::Pass)
}

pub(crate) fn registry_data(c: &mut Ctx<'_, State>, body: &[u8]) -> Result<(), TranslateError> {
    let mut packet = decode_registry_data(body)?;
    if translate_registry(c, &mut packet, no_before, entry)? == Outcome::SourceOnly {
        return Ok(());
    }
    let registry = packet.registry;
    let first = SOUND_FIRST
        .iter()
        .find(|pair| registry == pair.sound_variant);
    let held = SOUND_FIRST.iter().any(|pair| registry == pair.variant);
    if first.is_none() && !held {
        return insert_packet(
            c,
            clientbound_v777::configuration_clientbound::REGISTRY_DATA,
            &packet,
        );
    }
    let mut bytes = Vec::new();
    VarInt(clientbound_v777::configuration_clientbound::REGISTRY_DATA)
        .encode(&mut bytes)
        .map_err(|_| TranslateError::Internal)?;
    packet
        .encode(&mut bytes)
        .map_err(|_| TranslateError::Internal)?;
    if let Some(pair) = first {
        c.out.raw(&bytes)?;
        return release(&mut c.state.held, Some(pair.variant), &mut c.out);
    }
    put_raw(&mut c.state.held, &bytes)
}

fn entry(c: &mut Ctx<'_, State>, entry: RegistryEntry<'_>) -> Result<(), TranslateError> {
    let mut removed = Removed::default();
    rewrite(entry.tag, &mut removed);
    c.session.count_pruned(removed.attributes);
    c.session.count_degraded(removed.components);
    if let Some(form) = SOUND_FORMS
        .iter()
        .find(|form| entry.registry == form.registry)
    {
        fill_sounds(entry.tag, form);
    }
    Ok(())
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    let mut removed = Removed::default();
    rewrite(tag, &mut removed);
    removed.attributes.saturating_add(removed.components)
}

fn release(
    pending: &mut Vec<u8>,
    only: Option<&str>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let held = core::mem::take(pending);
    for packet in record_packets(&held) {
        let packet = packet?;
        if only.is_none_or(|name| held_registry(packet) == Some(name)) {
            out.raw(packet)?;
        } else {
            put_raw(&mut *pending, packet)?;
        }
    }
    Ok(())
}

fn held_registry(packet: &[u8]) -> Option<&str> {
    let mut input = packet;
    VarInt::decode(&mut input).ok()?;
    <&str>::decode(&mut input).ok()
}

#[derive(Default)]
struct Removed {
    attributes: u64,
    components: u64,
}

static WALK: CompoundWalk<KeyField, Removed> = CompoundWalk {
    keys: KeyWalk {
        keys: substitute,
        hint: |name| {
            if name == TYPE {
                KeyField::Particle
            } else {
                KeyField::Other
            }
        },
        list_hint: |_| KeyField::Other,
        sound: SoundRule::of(
            Schema::of(PROTOCOL_26_3),
            0,
            ListSounds::AnyDirectsAll,
            SoundIdKey::Skip,
        ),
    },
    reshape: remove_source_only,
    field: |_, _, _| None,
    predicates: |_, _| 0,
};

fn rewrite(tag: &mut NbtTag, removed: &mut Removed) {
    let lost = WALK.tag_in(&HOVERS, tag, KeyField::Other, removed);
    removed.components = removed.components.saturating_add(lost);
}

fn remove_source_only(compound: &mut NbtCompound, removed: &mut Removed) {
    compound.child_tags.retain(|(key, _)| {
        let counter = if source_only_attribute(key) {
            &mut removed.attributes
        } else if source_only_component(HOVERS.layouts, key.strip_prefix('!').unwrap_or(key)) {
            &mut removed.components
        } else {
            return true;
        };
        *counter = counter.saturating_add(1);
        false
    });
    fluid_predicate(compound);
}

pub(crate) fn transfer(
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut entries = 0;
    out.edit(id, body, |e| {
        e.read::<&[u8]>()?;
        e.read::<VarInt>()?;
        entries = VarInt::decode(&mut e.rest()).map_err(|_| MALFORMED)?.0;
        let tail = e.read_to(&[])?;
        e.remove(&tail)
    })?;
    if entries != 0 {
        session.count_degraded(1);
    }
    Ok(Handled::Done)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyField {
    Particle,
    Other,
}

fn substitute(field: KeyField, key: &mut String) {
    let rows = KeySubstitute::rows(&crate::data::KEY_SUBSTITUTES, key);
    let candidates = || rows.iter();
    let preferred =
        candidates().find(|row| (row.registry == PARTICLE_TYPE) == (field == KeyField::Particle));
    if let Some(row) = preferred.or_else(|| candidates().next()) {
        *key = row.substitute.to_string();
    }
}

fn fluid_predicate(compound: &mut NbtCompound) {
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

fn fill_sounds(tag: &mut NbtTag, form: &SoundForm) {
    let NbtTag::Compound(root) = tag else {
        return;
    };
    if form.groups.is_empty() {
        fill_fields(root, form.fields);
        return;
    }
    for group in form.groups {
        if root.get(group).is_none() {
            root.put_component(group, NbtCompound::new());
        }
        if let Some(NbtTag::Compound(compound)) = child_mut(root, group) {
            fill_fields(compound, form.fields);
        }
    }
}

fn fill_fields(compound: &mut NbtCompound, fields: &[&str]) {
    for field in fields {
        if compound.get(field).is_none() {
            compound.put_string(field, EMPTY_SOUND.to_string());
        }
    }
}

fn source_only_attribute(name: &str) -> bool {
    let Some(older) = HOVERS
        .layouts
        .and_then(|pair| pair.older.environment_attributes)
    else {
        return false;
    };
    EnvironmentAttribute::read(name).is_some_and(|key| older.id(key).is_none())
}

fn read_names(hop: Direction, string: WireString<'_>) -> bool {
    let WireString::Key(key) = string else {
        return false;
    };
    hop == Direction::Down
        && core::str::from_utf8(key).is_ok_and(|key| {
            key == FLUIDS
                || source_only_attribute(key)
                || source_only_component(HOVERS.layouts, key.strip_prefix('!').unwrap_or(key))
        })
}
