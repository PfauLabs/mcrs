use alloc::string::ToString;

use mcrs_minecraft_command_tree::ArgumentForm;
use mcrs_minecraft_keys::command_suggestion_type as suggestion;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    ArgumentValue, argument_value, resource_argument, resource_id, resource_location_id,
};
use mcrs_minecraft_resource::ResourceLocation;

use mcrs_minecraft_protocol_layout::registry_ids::v778::command_argument_type as newer;

const STRING_WORD: i32 = 0;
const STRING_QUOTED: i32 = 1;
const STRING_GREEDY: i32 = 2;

const BOUND_FLAGS: u8 = 0x03;

pub(crate) fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let whole = e.span(|e| {
        let field = e.read::<VarInt>()?;
        let form = u32::try_from(field.value().0)
            .ok()
            .and_then(|id| hop.down.from.command_arguments.form(id))
            .ok_or(MALFORMED)?;
        let value = argument_value(e, form)?;
        Ok((field, value, form))
    })?;
    let (field, value, form) = *whole.value();
    let id = field.value().0;
    let source = u32::try_from(id).map_err(|_| MALFORMED)?;
    let remap = &hop.down.command_argument_type;
    let string_kind = match source {
        newer::QUOTED_STRING => Some(STRING_QUOTED),
        newer::GREEDY_STRING => Some(STRING_GREEDY),
        newer::WORD | newer::PATTERN => Some(STRING_WORD),
        _ => None,
    };
    if let Some(kind) = string_kind {
        return e.replace(&whole, &(VarInt(remap.wire(source)?), VarInt(kind)));
    }
    if source == newer::TIME {
        let minimum = match value {
            ArgumentValue::Range {
                minimum: Some(bytes),
                ..
            } => i32::from_be_bytes(bytes.try_into().map_err(|_| TranslateError::Internal)?),
            _ => 0,
        };
        return e.replace(&whole, &(VarInt(remap.wire(source)?), minimum));
    }
    if let (ArgumentForm::Registry(kind), ArgumentValue::Registry(name)) = (form, value) {
        let location = ResourceLocation::read(name.value()).map_err(|_| MALFORMED)?;
        let canonical = location.len() == name.value().len();
        let hold = if canonical {
            session.registry_hold(hop.older, name.value())
        } else {
            session.registry_hold(hop.older, &location.to_string())
        };
        let Some(written) = resource_argument(hold, kind) else {
            return e.replace(&whole, &VarInt(resource_location_id(hop)?));
        };
        e.replace_var_int(&field, resource_id(hop, written)?)?;
        if !canonical {
            e.replace(&name, &location)?;
        }
        return Ok(());
    }
    let target_form = u32::try_from(remap.wire(source)?)
        .ok()
        .and_then(|target| hop.down.to.command_arguments.form(target));
    if form != ArgumentForm::Plain && target_form == Some(ArgumentForm::Plain) {
        return e.replace(&whole, &VarInt(remap.wire(source)?));
    }
    let target = remap.wire(source)?;
    e.replace_var_int(&field, target)?;
    match value {
        ArgumentValue::Range { flags, .. } | ArgumentValue::Flags(flags) => {
            let bits = *flags.value();
            if bits & !BOUND_FLAGS != 0 {
                e.replace(&flags, &(bits & BOUND_FLAGS))?;
            }
            Ok(())
        }
        ArgumentValue::Bool(flag) if *flag.value() > 1 => e.replace(&flag, &1u8),
        _ => Ok(()),
    }
}

pub(crate) fn suggestions(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let whole = e.span(|e| {
        let id = e.read::<VarInt>()?;
        let key = usize::try_from(id.value().0)
            .ok()
            .and_then(|at| suggestion::ENTRIES.get(at))
            .copied()
            .ok_or(MALFORMED)?;
        if key != suggestion::LITERAL {
            return Ok(key);
        }
        for _ in 0..*e.length()?.value() {
            e.read::<&str>()?;
        }
        Ok(suggestion::ASK_SERVER)
    })?;
    let key = *whole.value();
    e.replace(&whole, &key)
}
