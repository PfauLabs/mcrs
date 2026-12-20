use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::registry_ids::v777::command_argument_type::{
    CONTEXT_FLOAT_PROVIDER, CONTEXT_INT_PROVIDER, FEATURE, ITEM_SLOTS, RESOURCE, RESOURCE_KEY,
    RESOURCE_LOCATION, RESOURCE_OR_TAG, RESOURCE_OR_TAG_KEY, RESOURCE_SELECTOR, SLOT_SOURCE,
    STRING, SWING_ANIMATION,
};
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Part, Records, RegistryHold, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Handled;
use mcrs_minecraft_protocol_translation_rules::{
    NodeChecks, argument_id, argument_properties, command_nodes, suggestion_name,
};

const CONFIGURED_FEATURE: &str = "minecraft:worldgen/configured_feature";

const RENAMED: [(&str, &str); 6] = [
    ("minecraft:worldgen/feature", CONFIGURED_FEATURE),
    (
        "minecraft:worldgen/carver",
        "minecraft:worldgen/configured_carver",
    ),
    (
        "minecraft:worldgen/carver_type",
        "minecraft:worldgen/carver",
    ),
    (
        "minecraft:worldgen/feature_type",
        "minecraft:worldgen/feature",
    ),
    (
        "minecraft:worldgen/material_condition_type",
        "minecraft:worldgen/material_condition",
    ),
    (
        "minecraft:worldgen/material_rule_type",
        "minecraft:worldgen/material_rule",
    ),
];

const WITHOUT_COUNTERPART: [&str; 2] = [
    "minecraft:worldgen/material_condition",
    "minecraft:worldgen/material_rule",
];

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut edits = core::mem::take(&mut session.edits);
    let state = &*session;
    let written = out.edit(&mut edits, target::COMMANDS, body, |e| {
        command_nodes(
            e,
            NodeChecks::Lenient,
            |e| parser(hop, state, e),
            suggestion_name,
        )
    });
    session.edits = edits;
    written.map(|()| Handled::Done)
}

fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    match id {
        CONTEXT_FLOAT_PROVIDER | CONTEXT_INT_PROVIDER => {
            e.replace(&field, &argument_id(RESOURCE_LOCATION)?)
        }
        SLOT_SOURCE => e.replace(&field, &argument_id(ITEM_SLOTS)?),
        FEATURE => e.replace(
            &field,
            &(argument_id(RESOURCE_KEY)?, CONFIGURED_FEATURE.as_bytes()),
        ),
        SWING_ANIMATION => e.replace(&field, &(argument_id(STRING)?, VarInt(0))),
        _ => {
            let mapped = hop.down.command_argument_type.wire(id)?;
            properties(hop, session, &field, mapped, e)
        }
    }
}

fn properties<'a>(
    hop: &HopContext,
    session: &SessionState,
    field: &Part<'a, VarInt>,
    mapped: i32,
    e: &mut Editor<'a, '_>,
) -> Result<(), TranslateError> {
    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    match id {
        RESOURCE_OR_TAG | RESOURCE_OR_TAG_KEY | RESOURCE | RESOURCE_KEY | RESOURCE_SELECTOR => {
            let registry = e.read::<&[u8]>()?;
            let name = core::str::from_utf8(registry.value()).map_err(|_| MALFORMED)?;
            if WITHOUT_COUNTERPART.contains(&name) {
                e.remove(&registry)?;
                return e.replace(field, &argument_id(RESOURCE_LOCATION)?);
            }
            let renamed = RENAMED
                .iter()
                .find_map(|(from, to)| (*from == name).then_some(*to))
                .unwrap_or(name);
            let hold = session.registry_hold(hop.older, renamed);
            let key_form = match (hold, id) {
                (RegistryHold::Absent, _) | (RegistryHold::InVersion, RESOURCE_SELECTOR) => {
                    e.remove(&registry)?;
                    return e.replace(field, &argument_id(RESOURCE_LOCATION)?);
                }
                (RegistryHold::InVersion, RESOURCE) => RESOURCE_KEY,
                (RegistryHold::InVersion, RESOURCE_OR_TAG) => RESOURCE_OR_TAG_KEY,
                _ => id,
            };
            let target = if key_form == id {
                mapped
            } else {
                hop.down.command_argument_type.wire(key_form)?
            };
            if target != field.value().0 {
                e.replace(field, &VarInt(target))?;
            }
            if renamed != name {
                e.replace(&registry, &renamed.as_bytes())?;
            }
            Ok(())
        }
        _ => {
            if mapped != field.value().0 {
                e.replace(field, &VarInt(mapped))?;
            }
            argument_properties(e, id)
        }
    }
}
