use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_776::{argument_properties, command_nodes};
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Records, RegistryHold, SessionState, TranslateError,
};

const RESOURCE_LOCATION: i32 = 36;
const RESOURCE_OR_TAG: i32 = 44;
const RESOURCE_OR_TAG_KEY: i32 = 45;
const RESOURCE: i32 = 46;
const RESOURCE_KEY: i32 = 47;
const RESOURCE_SELECTOR: i32 = 48;

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut edits = core::mem::take(&mut session.edits);
    let state = &*session;
    let written = out.edit(&mut edits, target::COMMANDS, body, |e| {
        command_nodes(e, |e| parser(hop, state, e))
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
    let id = field.value().0;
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
                return e.replace(&field, &VarInt(RESOURCE_LOCATION));
            }
        };
    }
    let mapped = hop
        .down
        .command_argument_type
        .wire(u32::try_from(written).map_err(|_| MALFORMED)?)?;
    if mapped != id {
        e.replace(&field, &VarInt(mapped))?;
    }
    if is_resource {
        return e.read::<&[u8]>().map(drop);
    }
    argument_properties(e, id)
}
