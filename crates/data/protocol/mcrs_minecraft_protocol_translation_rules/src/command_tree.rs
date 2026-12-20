use mcrs_minecraft_command_tree::{
    ArgumentForm, COMMAND_ARGUMENTS_777, DEFINED_FLAGS, KIND_ARGUMENT, KIND_LITERAL, KIND_MASK,
    REDIRECT, SUGGESTIONS,
};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::registry_ids::v776::command_argument_type::{
    RESOURCE, RESOURCE_KEY, RESOURCE_LOCATION, RESOURCE_OR_TAG, RESOURCE_OR_TAG_KEY,
    RESOURCE_SELECTOR,
};
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Part, Records, RegistryHold, SessionState, TranslateError,
};
use mcrs_minecraft_text::RawText;

pub fn argument_id(id: u32) -> Result<VarInt, TranslateError> {
    i32::try_from(id).map(VarInt).map_err(|_| MALFORMED)
}

pub fn command_tree(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut edits = core::mem::take(&mut session.edits);
    let state = &*session;
    let written = out.edit(&mut edits, target, body, |e| {
        command_nodes(
            e,
            NodeChecks::Lenient,
            |e| parser(hop, state, e),
            suggestion_name,
        )
    });
    session.edits = edits;
    written
}

fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    let is_resource = matches!(
        id,
        RESOURCE_OR_TAG | RESOURCE_OR_TAG_KEY | RESOURCE | RESOURCE_KEY | RESOURCE_SELECTOR
    );
    let mut written = id;
    if is_resource {
        let mut rest = e.rest();
        let registry = <&[u8]>::decode(&mut rest).map_err(|_| MALFORMED)?;
        let name = core::str::from_utf8(registry).map_err(|_| MALFORMED)?;
        written = match (session.registry_hold(hop.older, name), id) {
            (RegistryHold::Held, id) => id,
            (RegistryHold::InVersion, RESOURCE) => RESOURCE_KEY,
            (RegistryHold::InVersion, RESOURCE_OR_TAG) => RESOURCE_OR_TAG_KEY,
            (RegistryHold::InVersion, RESOURCE_KEY | RESOURCE_OR_TAG_KEY) => id,
            (RegistryHold::InVersion, _) | (RegistryHold::Absent, _) => {
                let registry = e.read::<&[u8]>()?;
                e.remove(&registry)?;
                return e.replace(&field, &argument_id(RESOURCE_LOCATION)?);
            }
        };
    }
    let mapped = hop.down.command_argument_type.wire(written)?;
    if mapped != field.value().0 {
        e.replace(&field, &VarInt(mapped))?;
    }
    if is_resource {
        return e.read::<&[u8]>().map(drop);
    }
    argument_properties(e, id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeChecks {
    Lenient,
    Strict,
}

#[derive(Clone, Copy, Debug)]
pub enum ArgumentValue<'a> {
    Plain,
    Range {
        flags: Part<'a, u8>,
        minimum: Option<&'a [u8]>,
    },
    Flags(Part<'a, u8>),
    Bool(Part<'a, u8>),
    Pattern,
    VarInt,
    Registry(Part<'a, &'a str>),
}

pub fn command_nodes<'a>(
    e: &mut Editor<'a, '_>,
    checks: NodeChecks,
    mut parser: impl FnMut(&mut Editor<'a, '_>) -> Result<(), TranslateError>,
    mut suggestions: impl FnMut(&mut Editor<'a, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let nodes = count(e, checks)?;
    for _ in 0..nodes {
        let flags = e.read::<u8>()?;
        let bits = *flags.value();
        for _ in 0..count(e, checks)? {
            e.read::<VarInt>()?;
        }
        if bits & REDIRECT != 0 {
            e.read::<VarInt>()?;
        }
        let kind = bits & KIND_MASK;
        let suggested = bits & SUGGESTIONS != 0;
        let suggested = match checks {
            NodeChecks::Lenient => suggested,
            NodeChecks::Strict => {
                if kind == KIND_MASK {
                    return Err(MALFORMED);
                }
                let defined = if kind == KIND_ARGUMENT {
                    DEFINED_FLAGS
                } else {
                    DEFINED_FLAGS & !SUGGESTIONS
                };
                if bits & !defined != 0 {
                    e.replace(&flags, &(bits & defined))?;
                }
                suggested && kind == KIND_ARGUMENT
            }
        };
        if kind == KIND_LITERAL || kind == KIND_ARGUMENT {
            match checks {
                NodeChecks::Lenient => drop(e.read::<&[u8]>()?),
                NodeChecks::Strict => drop(e.read::<&str>()?),
            }
        }
        if kind == KIND_ARGUMENT {
            parser(e)?;
        }
        if suggested {
            suggestions(e)?;
        }
    }
    if checks == NodeChecks::Strict {
        e.read::<VarInt>()?;
        if !e.rest().is_empty() {
            return Err(MALFORMED);
        }
    }
    Ok(())
}

fn count(e: &mut Editor<'_, '_>, checks: NodeChecks) -> Result<usize, TranslateError> {
    let count = e.read::<VarInt>()?.value().0;
    match checks {
        NodeChecks::Lenient => Ok(usize::try_from(count).unwrap_or(0)),
        NodeChecks::Strict => usize::try_from(count).map_err(|_| MALFORMED),
    }
}

pub fn suggestion_name(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<&[u8]>().map(drop)
}

pub fn argument_value<'a>(
    e: &mut Editor<'a, '_>,
    form: ArgumentForm,
) -> Result<ArgumentValue<'a>, TranslateError> {
    match form {
        ArgumentForm::Fixed(width) => e.bytes(width).map(|_| ArgumentValue::Plain),
        ArgumentForm::Plain => Ok(ArgumentValue::Plain),
        ArgumentForm::Range(width) => {
            let flags = e.read::<u8>()?;
            let bits = *flags.value();
            let minimum = if bits & 1 != 0 {
                Some(*e.bytes(width)?.value())
            } else {
                None
            };
            if bits & 2 != 0 {
                e.bytes(width)?;
            }
            Ok(ArgumentValue::Range { flags, minimum })
        }
        ArgumentForm::Flags => e.read::<u8>().map(ArgumentValue::Flags),
        ArgumentForm::Bool => e.read::<u8>().map(ArgumentValue::Bool),
        ArgumentForm::Pattern => {
            e.read::<&str>()?;
            if *e.read::<u8>()?.value() != 0 {
                let mut rest = e.rest();
                RawText::decode(&mut rest).map_err(|_| MALFORMED)?;
                e.read_to(rest)?;
            }
            Ok(ArgumentValue::Pattern)
        }
        ArgumentForm::VarInt => e.read::<VarInt>().map(|_| ArgumentValue::VarInt),
        ArgumentForm::Registry => e.read::<&str>().map(ArgumentValue::Registry),
    }
}

pub fn argument_properties(e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    let form = COMMAND_ARGUMENTS_777
        .form(id)
        .unwrap_or(ArgumentForm::Plain);
    argument_value(e, form).map(drop)
}
