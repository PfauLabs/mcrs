use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, HopContext, MALFORMED, Records, RegistryHold, SessionState, TranslateError,
};

const KIND_MASK: u8 = 0x03;
const KIND_LITERAL: u8 = 1;
const KIND_ARGUMENT: u8 = 2;
const HAS_REDIRECT: u8 = 0x08;
const HAS_SUGGESTIONS: u8 = 0x10;

const FLOAT: i32 = 1;
const DOUBLE: i32 = 2;
const INTEGER: i32 = 3;
const LONG: i32 = 4;
const ENTITY: i32 = 6;
const SCORE_HOLDER: i32 = 31;
const TIME: i32 = 43;
const STRING: i32 = 5;
const ITEM_SLOTS: i32 = 35;
const RESOURCE_LOCATION: i32 = 36;
const RESOURCE_OR_TAG: i32 = 44;
const RESOURCE_OR_TAG_KEY: i32 = 45;
const RESOURCE: i32 = 46;
const RESOURCE_KEY: i32 = 47;
const RESOURCE_SELECTOR: i32 = 48;
const CONTEXT_FLOAT_PROVIDER: i32 = 55;
const CONTEXT_INT_PROVIDER: i32 = 56;
const SLOT_SOURCE: i32 = 57;
const FEATURE: i32 = 59;
const SWING_ANIMATION: i32 = 60;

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
    session: &SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    out.rewrite(target::COMMANDS, body, |c| {
        command_nodes(c, |c| parser(hop, session, c))
    })
    .map(|()| true)
}

fn parser(
    hop: &HopContext,
    session: &SessionState,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let at = c.at();
    let id = c.var_int()?;
    c.cut(at)?;
    match id {
        CONTEXT_FLOAT_PROVIDER | CONTEXT_INT_PROVIDER => c.put_encoded(&VarInt(RESOURCE_LOCATION)),
        SLOT_SOURCE => c.put_encoded(&VarInt(ITEM_SLOTS)),
        FEATURE => {
            c.put_encoded(&VarInt(RESOURCE_KEY))?;
            write_string(c, CONFIGURED_FEATURE)
        }
        SWING_ANIMATION => {
            c.put_encoded(&VarInt(STRING))?;
            c.put_encoded(&VarInt(0))
        }
        _ => {
            let mapped = hop
                .down
                .command_argument_type
                .wire(u32::try_from(id).map_err(|_| MALFORMED)?)?;
            properties(hop, session, id, mapped, c)
        }
    }
}

fn properties(
    hop: &HopContext,
    session: &SessionState,
    id: i32,
    mapped: i32,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    match id {
        RESOURCE_OR_TAG | RESOURCE_OR_TAG_KEY | RESOURCE | RESOURCE_KEY | RESOURCE_SELECTOR => {
            let at = c.at();
            let len = usize::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
            let name = core::str::from_utf8(c.bytes(len)?).map_err(|_| MALFORMED)?;
            c.cut(at)?;
            if WITHOUT_COUNTERPART.contains(&name) {
                return c.put_encoded(&VarInt(RESOURCE_LOCATION));
            }
            let renamed = RENAMED
                .iter()
                .find_map(|(from, to)| (*from == name).then_some(*to))
                .unwrap_or(name);
            let hold = session.registry_hold(hop.older, renamed);
            let key_form = match (hold, id) {
                (RegistryHold::Absent, _) => return c.put_encoded(&VarInt(RESOURCE_LOCATION)),
                (RegistryHold::InVersion, RESOURCE_SELECTOR) => {
                    return c.put_encoded(&VarInt(RESOURCE_LOCATION));
                }
                (RegistryHold::InVersion, RESOURCE) => RESOURCE_KEY,
                (RegistryHold::InVersion, RESOURCE_OR_TAG) => RESOURCE_OR_TAG_KEY,
                _ => id,
            };
            let target = if key_form == id {
                mapped
            } else {
                hop.down
                    .command_argument_type
                    .wire(u32::try_from(key_form).map_err(|_| MALFORMED)?)?
            };
            c.put_encoded(&VarInt(target))?;
            write_string(c, renamed)
        }
        _ => {
            c.put_encoded(&VarInt(mapped))?;
            argument_properties(c, id)
        }
    }
}

fn write_string(c: &mut Cursor<'_, '_>, text: &str) -> Result<(), TranslateError> {
    c.put_encoded(&VarInt(
        i32::try_from(text.len()).map_err(|_| TranslateError::Internal)?,
    ))?;
    c.put(text.as_bytes())
}

pub fn command_nodes<'a, 'o>(
    c: &mut Cursor<'a, 'o>,
    mut parser: impl FnMut(&mut Cursor<'a, 'o>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let nodes = c.var_int()?;
    for _ in 0..nodes {
        let [flags] = c.array()?;
        let children = c.var_int()?;
        for _ in 0..children {
            c.var_int()?;
        }
        if flags & HAS_REDIRECT != 0 {
            c.var_int()?;
        }
        let kind = flags & KIND_MASK;
        if kind == KIND_LITERAL || kind == KIND_ARGUMENT {
            c.string()?;
        }
        if kind == KIND_ARGUMENT {
            parser(c)?;
        }
        if flags & HAS_SUGGESTIONS != 0 {
            c.string()?;
        }
    }
    Ok(())
}

pub fn argument_properties(c: &mut Cursor<'_, '_>, id: i32) -> Result<(), TranslateError> {
    match id {
        FLOAT | INTEGER => ranged(c, 4),
        DOUBLE | LONG => ranged(c, 8),
        STRING => c.var_int().map(drop),
        ENTITY | SCORE_HOLDER => c.bytes(1).map(drop),
        TIME => c.bytes(4).map(drop),
        _ => Ok(()),
    }
}

fn ranged(c: &mut Cursor<'_, '_>, width: usize) -> Result<(), TranslateError> {
    let [flags] = c.array()?;
    let bounds = (flags & 1) + ((flags >> 1) & 1);
    c.bytes(usize::from(bounds) * width).map(drop)
}
