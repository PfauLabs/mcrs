use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::configuration_clientbound as target;

use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, Records, SessionState};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, RegistryEntry};

use crate::body;
use crate::enchantment;
use crate::state::State;
use mcrs_minecraft_item::dialog_field::{
    BODY, CAN_CLOSE_WITH_ESCAPE, CONTENTS, LABEL, NO, TITLE, YES,
};
use mcrs_minecraft_text::field_name::{ACTION, ID, TYPE};

const ENCHANTMENT: &str = "minecraft:enchantment";
const CONFIRMATION: &str = "minecraft:confirmation";
const RULES_TITLE: &str = "Rules of this server";
const PLAIN_MESSAGE: &str = "minecraft:plain_message";
const CUSTOM: &str = "minecraft:custom";
const ACCEPT_LABEL: &str = "Accept";
const DECLINE_LABEL: &str = "Decline";
pub(crate) const ACCEPT: &str = "mcrs:code_of_conduct/accept";
pub(crate) const DECLINE: &str = "mcrs:code_of_conduct/decline";

pub(crate) fn entry(
    c: &mut Ctx<'_, State>,
    entry: RegistryEntry<'_>,
) -> Result<(), TranslateError> {
    if entry.registry == ENCHANTMENT {
        c.session.count_degraded(enchantment::down(entry.tag));
    }
    c.session.count_degraded(body::keys(entry.tag));
    Ok(())
}

pub(crate) fn conduct(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    code_of_conduct(c.session, frame.body, &mut c.out)?;
    Ok(Handled::Done)
}

fn code_of_conduct(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let text = String::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let dialog = rules_dialog(text);
    out.edit(&mut session.edits, target::SHOW_DIALOG, &[], |e| {
        let here = e.here();
        e.insert(&here, &dialog)
    })?;
    session.count_emulation();
    Ok(())
}

fn rules_dialog(text: String) -> NbtCompound {
    let mut message = NbtCompound::new();
    message.put_string(TYPE, PLAIN_MESSAGE.to_string());
    message.put_string(CONTENTS, text);
    let mut dialog = NbtCompound::new();
    dialog.put_string(TYPE, CONFIRMATION.to_string());
    dialog.put_string(TITLE, RULES_TITLE.to_string());
    dialog.put(BODY, NbtTag::Compound(message));
    dialog.put_false(CAN_CLOSE_WITH_ESCAPE);
    dialog.put_component(YES, button(ACCEPT_LABEL, ACCEPT));
    dialog.put_component(NO, button(DECLINE_LABEL, DECLINE));
    dialog
}

fn button(label: &str, id: &str) -> NbtCompound {
    let mut action = NbtCompound::new();
    action.put_string(TYPE, CUSTOM.to_string());
    action.put_string(ID, id.to_string());
    let mut button = NbtCompound::new();
    button.put_string(LABEL, label.to_string());
    button.put_component(ACTION, action);
    button
}
