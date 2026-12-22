use alloc::string::ToString;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::configuration_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, same_key};

use crate::state::State;

const TYPE: &str = "type";
const ACTION: &str = "action";
const ID: &str = "id";
const CUSTOM: &str = "custom";
const WAITING_TYPES: [&str; 2] = ["minecraft:custom", "minecraft:dynamic/custom"];
const CODE_OF_CONDUCT: &str = "mcrs:code_of_conduct/accept";
const RULES: &str = "This server has rules that version 1.21.5 cannot show. \
                     Join with version 1.21.6 or later.";
const QUESTION: &str = "This server asks a question that version 1.21.5 cannot show. \
                        Join with version 1.21.6 or later.";

pub(crate) fn show(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let dialog = NbtTag::decode(&mut input).map_err(|_| MALFORMED)?;
    c.session.count_drop();
    if !any(&dialog, &waits) {
        return Ok(Handled::Done);
    }
    let conduct = any(&dialog, &|name, value| {
        name == ID && matches!(value, NbtTag::String(id) if id == CODE_OF_CONDUCT)
    });
    let text = NbtTag::String(if conduct { RULES } else { QUESTION }.to_string());
    c.out
        .edit(&mut c.session.edits, target::DISCONNECT, &[], |e| {
            let here = e.here();
            e.insert(&here, &text)
        })?;
    Ok(Handled::Done)
}

fn waits(name: &str, value: &NbtTag) -> bool {
    let NbtTag::String(value) = value else {
        return false;
    };
    match name {
        TYPE => WAITING_TYPES.iter().any(|waiting| same_key(waiting, value)),
        ACTION => value == CUSTOM,
        _ => false,
    }
}

fn any(tag: &NbtTag, found: &impl Fn(&str, &NbtTag) -> bool) -> bool {
    match tag {
        NbtTag::Compound(compound) => compound
            .child_tags
            .iter()
            .any(|(name, child)| found(name, child) || any(child, found)),
        NbtTag::List(items) => items.iter().any(|item| any(item, found)),
        _ => false,
    }
}
