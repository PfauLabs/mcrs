use alloc::string::ToString;

use mcrs_minecraft_command_tree::ArgumentForm;
use mcrs_minecraft_keys::command_suggestion_type as suggestion;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v777 as clientbound_v777;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Records, RegistryHold, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    ArgumentValue, NodeChecks, argument_value, command_nodes,
};
use mcrs_minecraft_resource::ResourceLocation;

use mcrs_minecraft_protocol_translation_core::registry_ids::v777::command_argument_type as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v778::command_argument_type as newer;

const STRING_WORD: i32 = 0;
const STRING_QUOTED: i32 = 1;
const STRING_GREEDY: i32 = 2;

const BOUND_FLAGS: u8 = 0x03;

const WITHOUT_PROPERTIES: [u32; 8] = [
    newer::VEC2,
    newer::VEC3,
    newer::LOOT_TABLE,
    newer::LOOT_PREDICATE,
    newer::LOOT_MODIFIER,
    newer::CONTEXT_FLOAT_PROVIDER,
    newer::CONTEXT_INT_PROVIDER,
    newer::SLOT_SOURCE,
];

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut edits = core::mem::take(&mut session.edits);
    let state = &*session;
    let written = out.edit(
        &mut edits,
        clientbound_v777::play_clientbound::COMMANDS,
        body,
        |e| {
            command_nodes(
                e,
                NodeChecks::Strict,
                |e| parser(hop, state, e),
                suggestions,
            )
        },
    );
    session.edits = edits;
    written
}

fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let whole = e.span(|e| {
        let field = e.read::<VarInt>()?;
        let form = u32::try_from(field.value().0)
            .ok()
            .and_then(ArgumentForm::native)
            .ok_or(MALFORMED)?;
        let value = argument_value(e, form)?;
        Ok((field, value))
    })?;
    let (field, value) = *whole.value();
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
    if WITHOUT_PROPERTIES.contains(&source) {
        return e.replace(&whole, &VarInt(remap.wire(source)?));
    }
    if let ArgumentValue::Registry(name) = value {
        let location = ResourceLocation::read(name.value()).map_err(|_| MALFORMED)?;
        let canonical = location.len() == name.value().len();
        let hold = if canonical {
            session.registry_hold(hop.older, name.value())
        } else {
            session.registry_hold(hop.older, &location.to_string())
        };
        let key_form = match source {
            newer::RESOURCE => Some(older::RESOURCE_KEY),
            newer::RESOURCE_OR_TAG => Some(older::RESOURCE_OR_TAG_KEY),
            _ => None,
        };
        let target = match (hold, key_form) {
            (RegistryHold::Held, _) => remap.wire(source)?,
            (RegistryHold::InVersion, Some(target)) => {
                i32::try_from(target).map_err(|_| MALFORMED)?
            }
            _ => {
                let location = remap.wire(newer::RESOURCE_LOCATION)?;
                return e.replace(&whole, &VarInt(location));
            }
        };
        if target != id {
            e.replace(&field, &VarInt(target))?;
        }
        if !canonical {
            e.replace(&name, &location)?;
        }
        return Ok(());
    }
    let target = remap.wire(source)?;
    if target != id {
        e.replace(&field, &VarInt(target))?;
    }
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

fn suggestions(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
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
