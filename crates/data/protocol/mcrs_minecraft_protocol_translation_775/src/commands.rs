use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_776::{argument_properties, command_nodes};
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, HopContext, MALFORMED, Records, RegistryHold, SessionState, TranslateError,
    read_var_int, take,
};

const RESOURCE_LOCATION: i32 = 36;
const RESOURCE_OR_TAG: i32 = 44;
const RESOURCE_OR_TAG_KEY: i32 = 45;
const RESOURCE: i32 = 46;
const RESOURCE_KEY: i32 = 47;
const RESOURCE_SELECTOR: i32 = 48;

pub(crate) fn down(
    hop: &HopContext,
    session: &SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.rewrite(target::COMMANDS, body, |c| {
        command_nodes(c, |c| parser(hop, session, c))
    })
}

fn parser(
    hop: &HopContext,
    session: &SessionState,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let at = c.at();
    let id = c.var_int()?;
    let is_resource = matches!(
        id,
        RESOURCE_OR_TAG | RESOURCE_OR_TAG_KEY | RESOURCE | RESOURCE_KEY | RESOURCE_SELECTOR
    );
    let mut written = id;
    if is_resource {
        let name = core::str::from_utf8(registry(c.rest())?).map_err(|_| MALFORMED)?;
        written = match (session.registry_hold(hop.older, name), id) {
            (RegistryHold::Held, id) => id,
            (RegistryHold::InVersion, RESOURCE) => RESOURCE_KEY,
            (RegistryHold::InVersion, RESOURCE_OR_TAG) => RESOURCE_OR_TAG_KEY,
            (RegistryHold::InVersion, RESOURCE_KEY | RESOURCE_OR_TAG_KEY) => id,
            (RegistryHold::InVersion, _) | (RegistryHold::Absent, _) => {
                c.string()?;
                c.cut(at)?;
                return c.put_encoded(&VarInt(RESOURCE_LOCATION));
            }
        };
    }
    let mapped = hop
        .down
        .command_argument_type
        .wire(u32::try_from(written).map_err(|_| MALFORMED)?)?;
    if mapped != id || written != id {
        c.cut(at)?;
        c.put_encoded(&VarInt(mapped))?;
    }
    if is_resource {
        return c.string().map(drop);
    }
    argument_properties(c, id)
}

fn registry(mut input: &[u8]) -> Result<&[u8], TranslateError> {
    let len = usize::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
    take(&mut input, len)
}
