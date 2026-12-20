use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use mcrs_minecraft_command_tree::{ArgumentParser, CommandNode, CommandNodeKind};
use mcrs_minecraft_command_tree::{ParserProperties, SuggestionType};
use mcrs_minecraft_keys::command_argument_type as argument;
use mcrs_minecraft_keys::command_suggestion_type as suggestion;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::configuration::{RegistryTags, TagGroup};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_resource::{ResourceLocation, rl};

use crate::data::registry_ids::v777::command_argument_type as older_argument;

use mcrs_minecraft_protocol_translation_core::ids::{v777, v778};
use mcrs_minecraft_protocol_translation_core::{Domain, Registry, RegistryHold};
use mcrs_minecraft_protocol_translation_core::{Editor, Records, SessionState};
use mcrs_minecraft_protocol_translation_core::{HopContext, Remap};
use mcrs_minecraft_protocol_translation_core::{Malformed, TranslateError};
use mcrs_minecraft_protocol_translation_rules::any_uuid;
use mcrs_minecraft_protocol_translation_rules::{
    ComponentDefaults, HoverItem, Hovers, KeySubstitute, ObjectContent, TextPacket,
    apply_block_rules, child_mut, direct_sound,
};
use mcrs_minecraft_protocol_translation_rules::{Fluids, TagJoin};

const SOURCE_ONLY_SYNCED: [&str; 2] = ["minecraft:block_sound_set", "minecraft:dispense_behavior"];

const SOURCE_ONLY_COMPONENTS: [&str; 1] = ["minecraft:dispense_behavior"];

pub(crate) static HOVERS: Hovers = Hovers {
    keys: &crate::data::KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
};

const TYPE: &str = "type";

const PARTICLE_TYPE: &str = "minecraft:particle_type";

const SOURCE_ONLY_ATTRIBUTES: [&str; 1] = ["minecraft:visual/has_sky_occluder"];

const EMPTY_SOUND: &str = "minecraft:intentionally_empty";

const SOUND_ID: &str = "sound_id";

const FLUID: &str = "minecraft:fluid";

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

const NODE_KIND_LITERAL: u8 = 0x01;
const NODE_KIND_ARGUMENT: u8 = 0x02;
const NODE_EXECUTABLE: u8 = 0x04;
const NODE_REDIRECT: u8 = 0x08;
const NODE_SUGGESTIONS: u8 = 0x10;
const NODE_RESTRICTED: u8 = 0x20;

const STRING_WORD: i32 = 0;
const STRING_QUOTED: i32 = 1;
const STRING_GREEDY: i32 = 2;

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id == v778::configuration_clientbound::REGISTRY_DATA {
        registry_data(hop, session, body, out)?;
        return Ok(true);
    }
    let flushed = !session.held.is_empty();
    release(session, None, out)?;
    if id == v778::configuration_clientbound::UPDATE_TAGS {
        let packet = tags(hop, session, body)?;
        out.edit(
            &mut session.edits,
            v777::configuration_clientbound::UPDATE_TAGS,
            &[],
            |e| put(e, &packet),
        )?;
        return Ok(true);
    }
    if id == v778::configuration_clientbound::COMMANDS {
        session.count_drop();
        return Ok(true);
    }
    if id == v778::configuration_clientbound::TRANSFER {
        return transfer(
            session,
            v777::configuration_clientbound::TRANSFER,
            body,
            out,
        );
    }
    if let Some((target, layout)) = text_packet(id)
        && let Some(degraded) = HOVERS.rewrite(out, &mut session.edits, target, layout, body)?
    {
        session.count_degraded(degraded);
        return Ok(true);
    }
    if flushed {
        out.copy(id, body)?;
    }
    Ok(flushed)
}

fn text_packet(id: i32) -> Option<(i32, TextPacket)> {
    let packet = match id {
        v778::configuration_clientbound::DISCONNECT => (
            v777::configuration_clientbound::DISCONNECT,
            TextPacket::Text,
        ),
        v778::configuration_clientbound::SERVER_LINKS => (
            v777::configuration_clientbound::SERVER_LINKS,
            TextPacket::ServerLinks,
        ),
        v778::configuration_clientbound::SHOW_DIALOG => (
            v777::configuration_clientbound::SHOW_DIALOG,
            TextPacket::Dialog,
        ),
        v778::configuration_clientbound::RESOURCE_PACK_PUSH => (
            v777::configuration_clientbound::RESOURCE_PACK_PUSH,
            TextPacket::ResourcePackPush,
        ),
        _ => return None,
    };
    Some(packet)
}

pub(crate) fn play_down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if id == v778::play_clientbound::UPDATE_TAGS {
        let packet = tags(hop, session, body)?;
        out.edit(
            &mut session.edits,
            v777::play_clientbound::UPDATE_TAGS,
            &[],
            |e| put(e, &packet),
        )?;
        return Ok(true);
    }
    if id == v778::play_clientbound::COMMANDS {
        let mut edits = core::mem::take(&mut session.edits);
        let written = out.edit(&mut edits, v777::play_clientbound::COMMANDS, &[], |e| {
            commands(hop, session, body, e)
        });
        session.edits = edits;
        written?;
        return Ok(true);
    }
    Ok(false)
}

fn malformed<E>(_: E) -> TranslateError {
    TranslateError::Malformed(Malformed::Body)
}

fn registry_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let mut packet =
        without_nbt_budget(|| ClientboundRegistryData::decode(&mut input)).map_err(malformed)?;
    if !input.is_empty() {
        return Err(TranslateError::Malformed(Malformed::Body));
    }
    let registry = packet.registry;
    if SOURCE_ONLY_SYNCED.iter().any(|name| registry == *name) {
        session.count_pruned(1);
        return Ok(());
    }
    session.note_synced_registry(hop.older, &registry.to_string());
    let form = SOUND_FORMS.iter().find(|form| registry == form.registry);
    for entry in &mut packet.entries {
        let data = entry.data.as_mut().ok_or(TranslateError::Unsupported)?;
        let tag = data.to_mut();
        let mut removed = Removed::default();
        rewrite(tag, &mut removed);
        session.count_pruned(removed.attributes);
        session.count_degraded(removed.components);
        if let Some(form) = form {
            fill_sounds(tag, form);
        }
    }
    let first = SOUND_FIRST
        .iter()
        .find(|pair| registry == pair.sound_variant);
    let held = SOUND_FIRST.iter().any(|pair| registry == pair.variant);
    if first.is_none() && !held {
        return out.edit(
            &mut session.edits,
            v777::configuration_clientbound::REGISTRY_DATA,
            &[],
            |e| put(e, &packet),
        );
    }
    let mut bytes = Vec::new();
    VarInt(v777::configuration_clientbound::REGISTRY_DATA)
        .encode(&mut bytes)
        .map_err(|_| TranslateError::Internal)?;
    packet
        .encode(&mut bytes)
        .map_err(|_| TranslateError::Internal)?;
    if let Some(pair) = first {
        out.raw(&bytes)?;
        return release(session, Some(pair.variant), out);
    }
    hold(session, &bytes)
}

fn hold(session: &mut SessionState, packet: &[u8]) -> Result<(), TranslateError> {
    let length = u32::try_from(packet.len()).map_err(|_| TranslateError::Internal)?;
    session.held.extend_from_slice(&length.to_be_bytes());
    session.held.extend_from_slice(packet);
    Ok(())
}

fn release(
    session: &mut SessionState,
    only: Option<&str>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let held = core::mem::take(&mut session.held);
    let mut rest = held.as_slice();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let length =
            usize::try_from(u32::from_be_bytes(*length)).map_err(|_| TranslateError::Internal)?;
        let (packet, tail) = tail
            .split_at_checked(length)
            .ok_or(TranslateError::Internal)?;
        rest = tail;
        if only.is_none_or(|name| held_registry(packet) == Some(name)) {
            out.raw(packet)?;
        } else {
            hold(session, packet)?;
        }
    }
    if !rest.is_empty() {
        return Err(TranslateError::Internal);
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
                let counter = if SOURCE_ONLY_ATTRIBUTES.contains(&key.as_str()) {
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
                    NbtTag::String(key) if name != SOUND_ID && source_only_sound(key) => {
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
                NbtTag::String(key) => source_only_sound(key),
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
) -> Result<bool, TranslateError> {
    let mut entries = 0;
    out.edit(&mut session.edits, id, body, |e| {
        e.read::<&[u8]>()?;
        e.read::<VarInt>()?;
        entries = VarInt::decode(&mut e.rest()).map_err(malformed)?.0;
        let tail = e.read_to(&[])?;
        e.remove(&tail)
    })?;
    if entries != 0 {
        session.count_degraded(1);
    }
    Ok(true)
}

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, hover_components)
}

fn hover_components(item: &str, components: &mut NbtCompound) -> u64 {
    let counted = |components: &NbtCompound| {
        components
            .child_tags
            .iter()
            .filter(|(key, _)| ComponentDefaults::counted(&crate::data::HOVER_DEFAULTS, item, key))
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
    SOURCE_ONLY_COMPONENTS.contains(&key)
}

fn source_only_sound(key: &str) -> bool {
    crate::data::SOURCE_ONLY_SOUNDS.binary_search(&key).is_ok()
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

enum TagRemap {
    Keep,
    Drop,
    Join(TagJoin),
}

impl TagRemap {
    fn of(hop: &HopContext, name: &str) -> Result<Self, TranslateError> {
        if SOURCE_ONLY_SYNCED.contains(&name) {
            return Ok(Self::Drop);
        }
        let Some(registry) = Registry::named(name) else {
            return Ok(Self::Keep);
        };
        let (newer, target) = (hop.newer, hop.older);
        let domain = Domain::Registry(registry);
        let fluids = if name == FLUID {
            Fluids::StillAndFlowing
        } else {
            Fluids::Still
        };
        Ok(match TagJoin::new(newer, target, domain, fluids)? {
            Some(join) => Self::Join(join),
            None if newer.domain_len(domain).is_none() => Self::Keep,
            None => Self::Drop,
        })
    }
}

fn tags<'b>(
    hop: &HopContext,
    session: &mut SessionState,
    body: &'b [u8],
) -> Result<ClientboundUpdateTags<'b>, TranslateError> {
    let mut input = body;
    let packet = ClientboundUpdateTags::decode(&mut input).map_err(malformed)?;
    if !input.is_empty() {
        return Err(TranslateError::Malformed(Malformed::Body));
    }
    let mut registries = Vec::with_capacity(packet.registries.len());
    let mut seen = Vec::new();
    for RegistryTags { registry, tags } in packet.registries {
        let name = registry.to_string();
        let mut tags = match TagRemap::of(hop, &name)? {
            TagRemap::Keep => tags,
            TagRemap::Drop => {
                session.count_pruned(1);
                continue;
            }
            TagRemap::Join(join) => {
                let mut joined = Vec::with_capacity(tags.len());
                for TagGroup { name, entries } in tags {
                    let entries = join.entries(session, &entries, &mut seen)?;
                    joined.push(TagGroup { name, entries });
                }
                joined
            }
        };
        if registry == "minecraft:entity_type" {
            derive_tags(&mut tags);
        }
        registries.push(RegistryTags { registry, tags });
    }
    Ok(ClientboundUpdateTags { registries })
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

fn commands(
    hop: &HopContext,
    session: &SessionState,
    body: &[u8],
    out: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let count = VarInt::decode(&mut input).map_err(malformed)?.0;
    put(out, &VarInt(count))?;
    for _ in 0..usize::try_from(count).map_err(malformed)? {
        let node = CommandNode::decode(&mut input).map_err(malformed)?;
        node_down(hop, session, &node, out)?;
    }
    let root = VarInt::decode(&mut input).map_err(malformed)?;
    put(out, &root)?;
    if !input.is_empty() {
        return Err(TranslateError::Malformed(Malformed::Body));
    }
    Ok(())
}

fn node_down(
    hop: &HopContext,
    session: &SessionState,
    node: &CommandNode<'_>,
    out: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let kind = match &node.kind {
        CommandNodeKind::Root => 0,
        CommandNodeKind::Literal(_) => NODE_KIND_LITERAL,
        CommandNodeKind::Argument { suggestions, .. } => {
            NODE_KIND_ARGUMENT
                | if suggestions.is_some() {
                    NODE_SUGGESTIONS
                } else {
                    0
                }
        }
    };
    let flags = kind
        | if node.executable { NODE_EXECUTABLE } else { 0 }
        | if node.redirect.is_some() {
            NODE_REDIRECT
        } else {
            0
        }
        | if node.restricted { NODE_RESTRICTED } else { 0 };
    put(out, &flags)?;
    put(out, &node.children)?;
    if let Some(redirect) = node.redirect {
        put(out, &redirect)?;
    }
    match &node.kind {
        CommandNodeKind::Root => Ok(()),
        CommandNodeKind::Literal(name) => put(out, &name.as_ref()),
        CommandNodeKind::Argument {
            name,
            parser,
            suggestions,
        } => {
            put(out, &name.as_ref())?;
            parser_down(hop, session, parser, out)?;
            match suggestions {
                Some(SuggestionType::Key(key)) => put(out, &key),
                Some(SuggestionType::Literal(_)) => put(out, &suggestion::ASK_SERVER),
                None => Ok(()),
            }
        }
    }
}

fn parser_down(
    hop: &HopContext,
    session: &SessionState,
    parser: &ArgumentParser<'_>,
    out: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let remap = &hop.down.command_argument_type;
    let source = u32::try_from(parser.id.0).map_err(malformed)?;
    let key = usize::try_from(source)
        .ok()
        .and_then(|at| argument::ENTRIES.get(at))
        .copied()
        .ok_or(TranslateError::MissingMapping {
            domain: remap.domain(),
            id: source,
        })?;
    let is = |keys: &[ResourceLocation<'_>]| keys.contains(&key);
    let string_kind = if key == argument::QUOTED_STRING {
        Some(STRING_QUOTED)
    } else if key == argument::GREEDY_STRING {
        Some(STRING_GREEDY)
    } else if is(&[argument::WORD, argument::PATTERN]) {
        Some(STRING_WORD)
    } else {
        None
    };
    if let Some(kind) = string_kind {
        write_target(out, remap, source)?;
        return put(out, &VarInt(kind));
    }
    if key == argument::TIME {
        write_target(out, remap, source)?;
        let minimum = match &parser.properties {
            ParserProperties::Time(range) => range.min.unwrap_or(0),
            _ => 0,
        };
        return put(out, &minimum);
    }
    if is(&[
        argument::VEC2,
        argument::VEC3,
        argument::LOOT_TABLE,
        argument::LOOT_PREDICATE,
        argument::LOOT_MODIFIER,
        argument::CONTEXT_FLOAT_PROVIDER,
        argument::CONTEXT_INT_PROVIDER,
        argument::SLOT_SOURCE,
    ]) {
        return write_target(out, remap, source);
    }
    if let ParserProperties::Registry(registry) = &parser.properties {
        let hold = session.registry_hold(hop.older, &registry.to_string());
        let key_form = if key == argument::RESOURCE {
            Some(older_argument::RESOURCE_KEY)
        } else if key == argument::RESOURCE_OR_TAG {
            Some(older_argument::RESOURCE_OR_TAG_KEY)
        } else {
            None
        };
        match (hold, key_form) {
            (RegistryHold::Held, _) => {}
            (RegistryHold::InVersion, Some(target)) => {
                put(out, &VarInt(i32::try_from(target).map_err(malformed)?))?;
                return put(out, &parser.properties);
            }
            _ => {
                let location = argument::ENTRIES
                    .iter()
                    .position(|entry| *entry == argument::RESOURCE_LOCATION)
                    .and_then(|at| u32::try_from(at).ok())
                    .ok_or(TranslateError::Internal)?;
                return write_target(out, remap, location);
            }
        }
    }
    write_target(out, remap, source)?;
    put(out, &parser.properties)
}

fn write_target(out: &mut Editor<'_, '_>, remap: &Remap, id: u32) -> Result<(), TranslateError> {
    let target = i32::try_from(remap.map(id)?).map_err(|_| TranslateError::Internal)?;
    put(out, &VarInt(target))
}

fn put(e: &mut Editor<'_, '_>, value: &impl Encode) -> Result<(), TranslateError> {
    let here = e.here();
    e.insert(&here, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_protocol_translation_rules::{
        BlockRule, FixedProperty, MappedProperty, MappedValue, apply_rule,
    };

    const BLOCK_NAME: &str = "Name";
    const BLOCK_PROPERTIES: &str = "Properties";

    static RULE: BlockRule = BlockRule {
        block: "minecraft:shelf_mushroom",
        dropped: &["flag"],
        fixed: &[FixedProperty {
            property: "layers",
            value: "3",
        }],
        mapped: &[MappedProperty {
            property: "facing",
            default: "north",
            values: &[
                MappedValue {
                    from: "north",
                    to: "south",
                },
                MappedValue {
                    from: "south",
                    to: "north",
                },
            ],
        }],
    };

    fn state(properties: Option<&[(&str, &str)]>) -> NbtCompound {
        let mut compound = NbtCompound::new();
        compound.put_string(BLOCK_NAME, RULE.block.to_owned());
        if let Some(properties) = properties {
            let mut values = NbtCompound::new();
            for (name, value) in properties {
                values.put_string(name, (*value).to_owned());
            }
            compound.put(BLOCK_PROPERTIES, NbtTag::Compound(values));
        }
        compound
    }

    fn properties(compound: &NbtCompound) -> Vec<(String, String)> {
        let Some(NbtTag::Compound(values)) = compound.get(BLOCK_PROPERTIES) else {
            return Vec::new();
        };
        let mut rows: Vec<(String, String)> = values
            .child_tags
            .iter()
            .filter_map(|(key, tag)| Some((key.clone(), tag.extract_string()?.to_owned())))
            .collect();
        rows.sort();
        rows
    }

    #[test]
    fn a_block_rule_drops_maps_and_fixes_the_properties_of_a_state() {
        let row = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let cases = [
            (
                Some(&[("facing", "south"), ("flag", "true"), ("age", "1")][..]),
                vec![row("age", "1"), row("facing", "north"), row("layers", "3")],
            ),
            (None, vec![row("facing", "south"), row("layers", "3")]),
            (
                Some(&[("facing", "west")][..]),
                vec![row("facing", "west"), row("layers", "3")],
            ),
        ];
        for (input, expected) in cases {
            let mut compound = state(input);
            apply_rule(&mut compound, &RULE);
            assert_eq!(properties(&compound), expected, "{input:?}");
        }
    }
}
