use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_layout::registry_ids::v770::command_argument_type::RESOURCE_SELECTOR;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{argument_parser, resource_location_id};

pub(crate) fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut input = e.rest();
    let id = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    if u32::try_from(id).map_err(|_| MALFORMED)? != RESOURCE_SELECTOR {
        return argument_parser(hop, session, e);
    }
    let field = e.read::<VarInt>()?;
    e.replace_var_int(&field, resource_location_id(hop)?)?;
    let registry = e.read::<&str>()?;
    e.remove(&registry)
}
