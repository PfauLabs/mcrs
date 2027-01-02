use alloc::string::{String, ToString};
use mcrs_minecraft_protocol_translation_core::Direction;

use mcrs_minecraft_protocol::configuration::{ClientboundCodeOfConduct, ClientboundShowDialog};
use mcrs_minecraft_protocol::nbt::{Compound, Tag};
use mcrs_minecraft_protocol::wire::decode_whole;
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::configuration_clientbound as target;

use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::{Frame, Records, SessionState};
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
    c.session
        .count_degraded(body::NBT_RULES.body(Direction::Down, entry.tag));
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
    let conduct: ClientboundCodeOfConduct = decode_whole(body)?;
    let packet = ClientboundShowDialog {
        dialog: rules_dialog(conduct.text.to_string()),
    };
    out.edit(target::SHOW_DIALOG, &[], |e| {
        let here = e.here();
        e.insert(&here, &packet)
    })?;
    session.count_emulation();
    Ok(())
}

fn rules_dialog(text: String) -> Compound {
    let mut message = Compound::new();
    message.insert(TYPE, PLAIN_MESSAGE.to_string());
    message.insert(CONTENTS, text);
    let mut dialog = Compound::new();
    dialog.insert(TYPE, CONFIRMATION.to_string());
    dialog.insert(TITLE, RULES_TITLE.to_string());
    dialog.insert(BODY, Tag::Compound(message));
    dialog.insert(CAN_CLOSE_WITH_ESCAPE, false);
    dialog.insert(YES, button(ACCEPT_LABEL, ACCEPT));
    dialog.insert(NO, button(DECLINE_LABEL, DECLINE));
    dialog
}

fn button(label: &str, id: &str) -> Compound {
    let mut action = Compound::new();
    action.insert(TYPE, CUSTOM.to_string());
    action.insert(ID, id.to_string());
    let mut button = Compound::new();
    button.insert(LABEL, label.to_string());
    button.insert(ACTION, action);
    button
}
