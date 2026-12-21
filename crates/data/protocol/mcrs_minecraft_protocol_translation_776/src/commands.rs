use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::registry_ids::v777::command_argument_type::{
    CONTEXT_FLOAT_PROVIDER, CONTEXT_INT_PROVIDER, FEATURE, ITEM_SLOTS, RESOURCE_KEY,
    RESOURCE_LOCATION, SLOT_SOURCE, STRING, SWING_ANIMATION,
};
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Part, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    ResourceKind, argument_id, argument_properties, resource_argument,
};

use crate::configuration::{CONFIGURED_FEATURE, renamed_registry};

const WITHOUT_COUNTERPART: [&str; 2] = [
    "minecraft:worldgen/material_condition",
    "minecraft:worldgen/material_rule",
];

pub(crate) fn parser(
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
    let Some(kind) = ResourceKind::of(id) else {
        e.replace_var_int(field, mapped)?;
        return argument_properties(e, id);
    };
    let registry = e.read::<&[u8]>()?;
    let name = core::str::from_utf8(registry.value()).map_err(|_| MALFORMED)?;
    if WITHOUT_COUNTERPART.contains(&name) {
        e.remove(&registry)?;
        return e.replace(field, &argument_id(RESOURCE_LOCATION)?);
    }
    let renamed = renamed_registry(name).unwrap_or(name);
    let hold = session.registry_hold(hop.older, renamed);
    let Some(written) = resource_argument(hold, kind) else {
        e.remove(&registry)?;
        return e.replace(field, &argument_id(RESOURCE_LOCATION)?);
    };
    let target = if written == kind {
        mapped
    } else {
        hop.down.command_argument_type.wire(written.id())?
    };
    e.replace_var_int(field, target)?;
    if renamed != name {
        e.replace(&registry, &renamed.as_bytes())?;
    }
    Ok(())
}
