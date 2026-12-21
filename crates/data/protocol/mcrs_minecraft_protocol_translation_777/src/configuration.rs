use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_protocol::PROTOCOL_26_3;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778 as clientbound_v778;
use mcrs_minecraft_protocol_translation_core::source_only_sound;
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_protocol::configuration::TagGroup;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use crate::state::State;

use mcrs_minecraft_environment_key::environment_attribute_keys::{
    ENVIRONMENT_ATTRIBUTE_777, EnvironmentAttribute,
};
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_777, DataComponentType,
};
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_777;
use mcrs_minecraft_protocol_translation_core::{Frame, Records, SessionState, next_raw};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::any_uuid;
use mcrs_minecraft_protocol_translation_rules::decode_registry_data;
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, HoverItem, Hovers, KeySubstitute, ObjectContent, Outcome, RegistryEntry,
    apply_block_rules, child_mut, direct_sound,
};
use mcrs_minecraft_protocol_translation_rules::{insert_packet, no_before, translate_registry};

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &crate::data::KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
};

const TYPE: &str = "type";

const PARTICLE_TYPE: &str = "minecraft:particle_type";

const EMPTY_SOUND: &str = "minecraft:intentionally_empty";

const SOUND_ID: &str = "sound_id";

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

struct DerivedTag {
    name: ResourceLocation<'static>,
    all_of: &'static [&'static str],
}

const ENTITY_TYPE_TAGS: [DerivedTag; 2] = [
    DerivedTag {
        name: rl!("minecraft:freeze_immune_entity_types"),
        all_of: &["minecraft:immune_to_freezing"],
    },
    DerivedTag {
        name: rl!("minecraft:ignores_poison_and_regen"),
        all_of: &[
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
    Records {
        buf: &mut c.state.held,
    }
    .raw(&bytes)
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

fn release(
    pending: &mut Vec<u8>,
    only: Option<&str>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let held = core::mem::take(pending);
    let mut rest = held.as_slice();
    while let Some(packet) = next_raw(&mut rest)? {
        if only.is_none_or(|name| held_registry(packet) == Some(name)) {
            out.raw(packet)?;
        } else {
            Records { buf: pending }.raw(packet)?;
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

fn rewrite(tag: &mut NbtTag, removed: &mut Removed) {
    match tag {
        NbtTag::Compound(compound) => {
            compound.child_tags.retain(|(key, _)| {
                let counter = if source_only_attribute(key) {
                    &mut removed.attributes
                } else if source_only_component(key) {
                    &mut removed.components
                } else {
                    return true;
                };
                *counter = counter.saturating_add(1);
                false
            });
            fluid_predicate(compound);
            apply_block_rules(compound, &crate::data::BLOCK_RULES);
            for (name, child) in &mut compound.child_tags {
                match child {
                    NbtTag::String(key)
                        if name != SOUND_ID && source_only_sound(PROTOCOL_26_3, key) =>
                    {
                        *child = direct_sound(core::mem::take(key));
                    }
                    NbtTag::String(key) if name != SOUND_ID => substitute(
                        if name == TYPE {
                            KeyField::Particle
                        } else {
                            KeyField::Other
                        },
                        key,
                    ),
                    NbtTag::String(_) => {}
                    _ => rewrite(child, removed),
                }
            }
        }
        NbtTag::List(list) => {
            let direct = list.iter().any(|child| match child {
                NbtTag::String(key) => source_only_sound(PROTOCOL_26_3, key),
                _ => false,
            });
            for child in list {
                match child {
                    NbtTag::String(key) => {
                        substitute(KeyField::Other, key);
                        if direct {
                            *child = direct_sound(core::mem::take(key));
                        }
                    }
                    _ => rewrite(child, removed),
                }
            }
        }
        NbtTag::String(key) => substitute(KeyField::Other, key),
        _ => {}
    }
}

pub(crate) fn transfer(
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut entries = 0;
    out.edit(&mut session.edits, id, body, |e| {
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

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, hover_components)
}

fn hover_components(item: &str, components: &mut NbtCompound) -> u64 {
    let counted = |components: &NbtCompound| {
        components
            .child_tags
            .iter()
            .filter(|(key, _)| COMPONENT_DEFAULTS_777.counted(item, key))
            .count()
    };
    let listed = counted(components);
    let mut tag = NbtTag::Compound(core::mem::replace(components, NbtCompound::new()));
    rewrite(&mut tag, &mut Removed::default());
    if let NbtTag::Compound(mapped) = tag {
        *components = mapped;
    }
    u64::try_from(listed.saturating_sub(counted(components))).unwrap_or(u64::MAX)
}

fn source_only_component(key: &str) -> bool {
    let key = key.strip_prefix('!').unwrap_or(key);
    DataComponentType::read(key).is_some_and(|key| DATA_COMPONENT_TYPE_777.id(key).is_none())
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
    if compound.get("fluids").is_none() {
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
    match child_mut(compound, "fluids") {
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

pub(crate) fn derive(
    _: &mut Ctx<'_, State>,
    name: &str,
    tags: &mut Vec<TagGroup<'_>>,
) -> Result<(), TranslateError> {
    if name == ENTITY_TYPE {
        derive_tags(tags);
    }
    Ok(())
}

fn derive_tags(tags: &mut Vec<TagGroup<'_>>) {
    for derived in &ENTITY_TYPE_TAGS {
        if tags.iter().any(|tag| tag.name == derived.name) {
            continue;
        }
        let mut sources = derived
            .all_of
            .iter()
            .map(|name| tags.iter().find(|tag| tag.name == *name));
        let Some(Some(first)) = sources.next() else {
            continue;
        };
        let rest: Option<Vec<&TagGroup<'_>>> = sources.collect();
        let Some(rest) = rest else {
            continue;
        };
        let entries = first
            .entries
            .iter()
            .filter(|entry| rest.iter().all(|tag| tag.entries.contains(entry)))
            .copied()
            .collect();
        tags.push(TagGroup {
            name: derived.name,
            entries,
        });
    }
}

fn source_only_attribute(name: &str) -> bool {
    EnvironmentAttribute::read(name).is_some_and(|key| ENVIRONMENT_ATTRIBUTE_777.id(key).is_none())
}
