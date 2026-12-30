use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::record_packets;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation_core::decode_registry_data;
use mcrs_minecraft_protocol_translation_core::{Direction, Frame, Records, SessionState, put_raw};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    AddedTag, Ctx, Handled, Outcome, RegistryEntry, child_mut, drop_source_only_tracks,
    retain_counted,
};
use mcrs_minecraft_protocol_translation_rules::{insert_packet, no_before, translate_registry};
use mcrs_minecraft_resource::rl;

use crate::body::{EMPTY_SOUND, NBT_RULES};
use crate::state::State;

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
    c.session
        .count_pruned(drop_source_only_attributes(entry.tag));
    c.session.count_pruned(drop_source_only_tracks(
        NBT_RULES.layouts,
        entry.registry,
        entry.tag,
    ));
    c.session
        .count_degraded(NBT_RULES.body(Direction::Down, entry.tag));
    if let Some(form) = SOUND_FORMS
        .iter()
        .find(|form| entry.registry == form.registry)
    {
        fill_sounds(entry.tag, form);
    }
    Ok(())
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

fn drop_source_only_attributes(body: &mut NbtTag) -> u64 {
    let NbtTag::Compound(body) = body else {
        return 0;
    };
    let Some(NbtTag::Compound(attributes)) = child_mut(body, "attributes") else {
        return 0;
    };
    retain_counted(&mut attributes.child_tags, |(name, _)| {
        !source_only_attribute(name)
    })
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
    let Some(older) = NBT_RULES
        .layouts
        .and_then(|pair| pair.older.environment_attributes)
    else {
        return false;
    };
    EnvironmentAttribute::read(name).is_some_and(|key| older.id(key).is_none())
}
