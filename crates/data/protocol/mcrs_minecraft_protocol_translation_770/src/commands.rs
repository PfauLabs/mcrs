use mcrs_minecraft_command_tree::{KIND_ARGUMENT, KIND_MASK, RESTRICTED, SUGGESTIONS};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_layout::registry_ids::v770::command_argument_type as older;
use mcrs_minecraft_protocol_layout::registry_ids::v771::command_argument_type as newer;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Part, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    argument_id, argument_parser, resource_location_id,
};

const ASK_SERVER: &str = "minecraft:ask_server";

pub(crate) fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut input = e.rest();
    let id = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    match u32::try_from(id).map_err(|_| MALFORMED)? {
        newer::HEX_COLOR => {
            let field = e.read::<VarInt>()?;
            e.replace(&field, &(argument_id(older::STRING)?, VarInt(0)))
        }
        newer::DIALOG => {
            let field = e.read::<VarInt>()?;
            e.replace_var_int(&field, resource_location_id(hop)?)
        }
        _ => argument_parser(hop, session, e),
    }
}

pub(crate) fn finish<'a>(
    e: &mut Editor<'a, '_>,
    flags: &Part<'a, u8>,
    argument: Option<&'a [u8]>,
) -> Result<(), TranslateError> {
    let bits = *flags.value();
    let mut written = bits & !RESTRICTED;
    if let Some(mut input) = argument
        && bits & KIND_MASK == KIND_ARGUMENT
        && bits & SUGGESTIONS == 0
    {
        let id = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        if matches!(
            u32::try_from(id).map_err(|_| MALFORMED)?,
            newer::LOOT_TABLE
                | newer::LOOT_PREDICATE
                | newer::LOOT_MODIFIER
                | newer::HEX_COLOR
                | newer::DIALOG
        ) {
            written |= SUGGESTIONS;
            let here = e.here();
            e.insert(&here, &ASK_SERVER)?;
        }
    }
    if written != bits {
        e.replace(flags, &written)?;
    }
    Ok(())
}
