use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Editor, HopContext, MALFORMED, Part, Records, RegistryHold, SessionState,
    TranslateError,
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
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut edits = core::mem::take(&mut session.edits);
    let state = &*session;
    let written = out.edit(&mut edits, target::COMMANDS, body, |e| {
        edit_command_nodes(e, |e| parser(hop, state, e))
    });
    session.edits = edits;
    written.map(|()| true)
}

fn parser(
    hop: &HopContext,
    session: &SessionState,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let id = field.value().0;
    match id {
        CONTEXT_FLOAT_PROVIDER | CONTEXT_INT_PROVIDER => {
            e.replace(&field, &VarInt(RESOURCE_LOCATION))
        }
        SLOT_SOURCE => e.replace(&field, &VarInt(ITEM_SLOTS)),
        FEATURE => e.replace(
            &field,
            &(VarInt(RESOURCE_KEY), CONFIGURED_FEATURE.as_bytes()),
        ),
        SWING_ANIMATION => e.replace(&field, &(VarInt(STRING), VarInt(0))),
        _ => {
            let mapped = hop
                .down
                .command_argument_type
                .wire(u32::try_from(id).map_err(|_| MALFORMED)?)?;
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
    let id = field.value().0;
    match id {
        RESOURCE_OR_TAG | RESOURCE_OR_TAG_KEY | RESOURCE | RESOURCE_KEY | RESOURCE_SELECTOR => {
            let registry = e.read::<&[u8]>()?;
            let name = core::str::from_utf8(registry.value()).map_err(|_| MALFORMED)?;
            if WITHOUT_COUNTERPART.contains(&name) {
                e.remove(&registry)?;
                return e.replace(field, &VarInt(RESOURCE_LOCATION));
            }
            let renamed = RENAMED
                .iter()
                .find_map(|(from, to)| (*from == name).then_some(*to))
                .unwrap_or(name);
            let hold = session.registry_hold(hop.older, renamed);
            let key_form = match (hold, id) {
                (RegistryHold::Absent, _) | (RegistryHold::InVersion, RESOURCE_SELECTOR) => {
                    e.remove(&registry)?;
                    return e.replace(field, &VarInt(RESOURCE_LOCATION));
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
            if target != id {
                e.replace(field, &VarInt(target))?;
            }
            if renamed != name {
                e.replace(&registry, &renamed.as_bytes())?;
            }
            Ok(())
        }
        _ => {
            if mapped != id {
                e.replace(field, &VarInt(mapped))?;
            }
            edit_argument_properties(e, id)
        }
    }
}

fn edit_command_nodes<'a>(
    e: &mut Editor<'a, '_>,
    mut parser: impl FnMut(&mut Editor<'a, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let nodes = e.read::<VarInt>()?.value().0;
    for _ in 0..nodes {
        let flags = *e.read::<u8>()?.value();
        let children = e.read::<VarInt>()?.value().0;
        for _ in 0..children {
            e.read::<VarInt>()?;
        }
        if flags & HAS_REDIRECT != 0 {
            e.read::<VarInt>()?;
        }
        let kind = flags & KIND_MASK;
        if kind == KIND_LITERAL || kind == KIND_ARGUMENT {
            e.read::<&[u8]>()?;
        }
        if kind == KIND_ARGUMENT {
            parser(e)?;
        }
        if flags & HAS_SUGGESTIONS != 0 {
            e.read::<&[u8]>()?;
        }
    }
    Ok(())
}

fn edit_argument_properties(e: &mut Editor<'_, '_>, id: i32) -> Result<(), TranslateError> {
    match id {
        FLOAT | INTEGER => edit_ranged(e, 4),
        DOUBLE | LONG => edit_ranged(e, 8),
        STRING => e.read::<VarInt>().map(drop),
        ENTITY | SCORE_HOLDER => e.bytes(1).map(drop),
        TIME => e.bytes(4).map(drop),
        _ => Ok(()),
    }
}

fn edit_ranged(e: &mut Editor<'_, '_>, width: usize) -> Result<(), TranslateError> {
    let flags = *e.read::<u8>()?.value();
    let bounds = (flags & 1) + ((flags >> 1) & 1);
    e.bytes(usize::from(bounds) * width).map(drop)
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
