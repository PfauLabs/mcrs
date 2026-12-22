use mcrs_minecraft_command_tree::ArgumentForm;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::registry_ids::v776::command_argument_type as older;
use mcrs_minecraft_protocol_layout::registry_ids::v777::command_argument_type::{
    CONTEXT_FLOAT_PROVIDER, CONTEXT_INT_PROVIDER, FEATURE, SLOT_SOURCE, SWING_ANIMATION,
};
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    argument_id, argument_value, resource_argument, resource_id, resource_location_id,
};

use crate::configuration::{CONFIGURED_FEATURE, renamed_registry, without_counterpart};

pub(crate) fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    match id {
        CONTEXT_FLOAT_PROVIDER | CONTEXT_INT_PROVIDER => {
            return e.replace_var_int(&field, resource_location_id(hop)?);
        }
        SLOT_SOURCE => return e.replace(&field, &argument_id(older::ITEM_SLOTS)?),
        FEATURE => {
            return e.replace(
                &field,
                &(
                    argument_id(older::RESOURCE_KEY)?,
                    CONFIGURED_FEATURE.as_bytes(),
                ),
            );
        }
        SWING_ANIMATION => return e.replace(&field, &(argument_id(older::STRING)?, VarInt(0))),
        _ => {}
    }
    let arguments = hop.down.from.command_arguments;
    let form = arguments.form(id).ok_or(MALFORMED)?;
    let ArgumentForm::Registry(kind) = form else {
        let mapped = hop.down.command_argument_type.wire(id)?;
        e.replace_var_int(&field, mapped)?;
        return argument_value(e, form).map(drop);
    };
    let registry = e.read::<&str>()?;
    let name = *registry.value();
    let renamed = renamed_registry(name).unwrap_or(name);
    let written = if without_counterpart(name) {
        None
    } else {
        resource_argument(session.registry_hold(hop.older, renamed), kind)
    };
    let Some(written) = written else {
        e.remove(&registry)?;
        return e.replace_var_int(&field, resource_location_id(hop)?);
    };
    e.replace_var_int(&field, resource_id(hop, written)?)?;
    if renamed != name {
        e.replace(&registry, &renamed)?;
    }
    Ok(())
}
