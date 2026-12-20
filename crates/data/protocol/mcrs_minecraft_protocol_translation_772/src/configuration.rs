use alloc::string::{String, ToString};
use alloc::vec::Vec;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::configuration::RegistryTags;
use mcrs_minecraft_protocol::configuration::{ClientboundRegistryData, ClientboundUpdateTags};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::TranslateError;
use mcrs_minecraft_protocol_translation_core::ids::v772;
use mcrs_minecraft_protocol_translation_core::ids::v772::configuration_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Domain, HopContext, Registry};
use mcrs_minecraft_protocol_translation_core::{Frame, MALFORMED, Records, SessionState};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};
use mcrs_minecraft_protocol_translation_rules::{Fluids, TagJoin};

use crate::body;
use crate::enchantment;
use crate::state::State;

const ENCHANTMENT: &str = "minecraft:enchantment";
const TYPE: &str = "type";
const CONFIRMATION: &str = "minecraft:confirmation";
const TITLE: &str = "title";
const RULES_TITLE: &str = "Rules of this server";
const BODY: &str = "body";
const PLAIN_MESSAGE: &str = "minecraft:plain_message";
const CONTENTS: &str = "contents";
const CAN_CLOSE_WITH_ESCAPE: &str = "can_close_with_escape";
const YES: &str = "yes";
const NO: &str = "no";
const LABEL: &str = "label";
const ACTION: &str = "action";
const CUSTOM: &str = "minecraft:custom";
const ID: &str = "id";
const ACCEPT_LABEL: &str = "Accept";
const DECLINE_LABEL: &str = "Decline";
pub(crate) const ACCEPT: &str = "mcrs:code_of_conduct/accept";
pub(crate) const DECLINE: &str = "mcrs:code_of_conduct/decline";

pub(crate) fn play_update_tags(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    tags(
        c.hop,
        c.session,
        v772::play_clientbound::UPDATE_TAGS,
        frame.body,
        &mut c.out,
    )?;
    Ok(Handled::Done)
}

pub(crate) fn update_tags(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    tags(
        c.hop,
        c.session,
        target::UPDATE_TAGS,
        frame.body,
        &mut c.out,
    )?;
    Ok(Handled::Done)
}

pub(crate) fn registry(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    registry_data(c.hop, c.session, frame.body, &mut c.out)?;
    Ok(Handled::Done)
}

pub(crate) fn conduct(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    code_of_conduct(c.session, frame.body, &mut c.out)?;
    Ok(Handled::Done)
}

fn registry_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let mut packet = without_nbt_budget(|| ClientboundRegistryData::decode(&mut input))
        .map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let registry = packet.registry.to_string();
    if !hop.older.has_data_registry(&registry) {
        session.count_pruned(1);
        return Ok(());
    }
    session.note_synced_registry(hop.older, &registry);
    for entry in &mut packet.entries {
        let Some(data) = entry.data.as_mut() else {
            continue;
        };
        let tag = data.to_mut();
        if registry == ENCHANTMENT {
            session.count_degraded(enchantment::down(tag));
        }
        session.count_degraded(body::keys(tag));
    }
    out.edit(&mut session.edits, target::REGISTRY_DATA, &[], |e| {
        let here = e.here();
        e.insert(&here, &packet)
    })
}

fn tags(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let packet = ClientboundUpdateTags::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let mut registries = Vec::with_capacity(packet.registries.len());
    let mut seen = Vec::new();
    for RegistryTags { registry, mut tags } in packet.registries {
        let name = registry.to_string();
        if let Some(static_registry) = Registry::named(&name) {
            let domain = Domain::Registry(static_registry);
            let Some(join) = TagJoin::new(hop.newer, hop.older, domain, Fluids::Still)? else {
                session.count_pruned(1);
                continue;
            };
            for group in &mut tags {
                group.entries = join.entries(session, &group.entries, &mut seen)?;
            }
        } else if !hop.older.has_data_registry(&name) {
            session.count_pruned(1);
            continue;
        }
        registries.push(RegistryTags { registry, tags });
    }
    let packet = ClientboundUpdateTags { registries };
    out.edit(&mut session.edits, target, &[], |e| {
        let here = e.here();
        e.insert(&here, &packet)
    })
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
