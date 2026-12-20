use alloc::vec::Vec;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireNbt;

use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol_translation_776::map_sound;
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Domain, Editor, Edits, HopContext, MALFORMED, Records, Registry, Remap, Remaps, SessionState,
    TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{FilterMask, TextPacket};

use crate::body::HOVERS;
use crate::registry_ids::v776::entity_type as newer_entity;
use crate::{commands, entity, particle};

const ATTRIBUTE: &str = "minecraft:attribute";
const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const NO_COLOUR: i32 = 21;

struct Stat {
    kind: i32,
    id: u32,
    amount: i32,
}

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = &hop.down;
    let written = match id {
        source::LOGIN => login(&mut session.edits, body, out),
        source::SOUND => out.edit(&mut session.edits, target::SOUND, body, |e| {
            map_sound(e, &down.sound_event)
        }),
        source::SOUND_ENTITY => out.edit(&mut session.edits, target::SOUND_ENTITY, body, |e| {
            map_sound(e, &down.sound_event)
        }),
        source::EXPLODE => {
            let mut stacks = Stacks::new(
                &hop.down,
                &session.writer_facts.get().holder_ids,
                &mut session.counters.degraded,
            );
            out.edit(&mut session.edits, target::EXPLODE, body, |e| {
                explosion(&mut stacks, e)
            })
        }
        source::SET_PLAYER_TEAM => {
            let mut degraded = 0u64;
            out.edit(&mut session.edits, target::SET_PLAYER_TEAM, body, |e| {
                degraded = team(e)?;
                Ok(())
            })?;
            session.count_degraded(degraded);
            Ok(())
        }
        source::UPDATE_ATTRIBUTES => attributes(hop, session, body, out),
        source::AWARD_STATS => {
            award_stats(down, &mut session.edits, target::AWARD_STATS, body, out)
        }
        source::COMMANDS => commands::command_tree(hop, session, target::COMMANDS, body, out),
        source::ADD_ENTITY => entity::add_entity(
            down,
            &mut session.edits,
            target::ADD_ENTITY,
            newer_entity::FALLING_BLOCK,
            body,
            out,
        ),
        source::SET_ENTITY_DATA => entity::entity_data(hop, session, body, out),
        source::ENTITY_EVENT => return entity::entity_event(hop, session, body, out),
        source::LEVEL_PARTICLES => {
            let mut stacks = Stacks::new(
                &hop.down,
                &session.writer_facts.get().holder_ids,
                &mut session.counters.degraded,
            );
            particle::level_particles(&mut stacks, &mut session.edits, body, out)
        }
        source::DEBUG_BLOCK_VALUE
        | source::DEBUG_CHUNK_VALUE
        | source::DEBUG_ENTITY_VALUE
        | source::DEBUG_EVENT => {
            session.count_drop();
            Ok(())
        }
        _ => {
            let Some((target, layout)) = text_packet(id) else {
                return Ok(false);
            };
            let Some(degraded) = HOVERS.rewrite(out, &mut session.edits, target, layout, body)?
            else {
                return Ok(false);
            };
            session.count_degraded(degraded);
            Ok(())
        }
    };
    written.map(|()| true)
}

fn text_packet(id: i32) -> Option<(i32, TextPacket)> {
    let packet = match id {
        source::SYSTEM_CHAT => (target::SYSTEM_CHAT, TextPacket::Text),
        source::SET_ACTION_BAR_TEXT => (target::SET_ACTION_BAR_TEXT, TextPacket::Text),
        source::SET_TITLE_TEXT => (target::SET_TITLE_TEXT, TextPacket::Text),
        source::SET_SUBTITLE_TEXT => (target::SET_SUBTITLE_TEXT, TextPacket::Text),
        source::DISCONNECT => (target::DISCONNECT, TextPacket::Text),
        source::TAB_LIST => (target::TAB_LIST, TextPacket::TabList),
        source::PLAYER_COMBAT_KILL => (target::PLAYER_COMBAT_KILL, TextPacket::CombatKill),
        source::OPEN_SCREEN => (target::OPEN_SCREEN, TextPacket::OpenScreen),
        source::DISGUISED_CHAT => (target::DISGUISED_CHAT, TextPacket::DisguisedChat),
        source::PLAYER_INFO_UPDATE => (target::PLAYER_INFO_UPDATE, TextPacket::PlayerInfoUpdate),
        source::COMMAND_SUGGESTIONS => {
            (target::COMMAND_SUGGESTIONS, TextPacket::CommandSuggestions)
        }
        source::SERVER_LINKS => (target::SERVER_LINKS, TextPacket::ServerLinks),
        source::MAP_ITEM_DATA => (target::MAP_ITEM_DATA, TextPacket::MapItemData),
        source::SHOW_DIALOG => (target::SHOW_DIALOG, TextPacket::DialogHolder),
        source::BOSS_EVENT => (target::BOSS_EVENT, TextPacket::BossEvent),
        source::SET_OBJECTIVE => (target::SET_OBJECTIVE, TextPacket::Objective),
        source::SET_SCORE => (target::SET_SCORE, TextPacket::Score),
        source::SERVER_DATA => (target::SERVER_DATA, TextPacket::Text),
        source::RESOURCE_PACK_PUSH => (target::RESOURCE_PACK_PUSH, TextPacket::ResourcePackPush),
        source::TEST_INSTANCE_BLOCK_STATUS => {
            (target::TEST_INSTANCE_BLOCK_STATUS, TextPacket::Text)
        }
        source::PLAYER_CHAT => (
            target::PLAYER_CHAT,
            TextPacket::PlayerChat(FilterMask::Words),
        ),
        _ => return None,
    };
    Some(packet)
}

fn login(edits: &mut Edits, body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    let head = body.len().checked_sub(2).ok_or(MALFORMED)?;
    out.edit(edits, target::LOGIN, body, |e| {
        e.bytes(head)?;
        let removed = e.bytes(1)?;
        e.remove(&removed)
    })
}

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    e.bytes(32)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(24)?;
    }
    particle::particle(stacks, e)?;
    map_sound(e, &down.sound_event)?;
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        particle::particle(stacks, e)?;
        e.bytes(8)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

fn team(e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    e.read::<&[u8]>()?;
    let method = *e.read::<u8>()?.value();
    if method != TEAM_ADD && method != TEAM_CHANGE {
        return Ok(0);
    }
    let name = e.read::<WireNbt>()?;
    let mut dropped = HOVERS.text(e, &name)?;
    let affixes = e.here();
    let prefix = e.read::<WireNbt>()?;
    dropped = dropped.saturating_add(HOVERS.text(e, &prefix)?);
    let suffix = e.read::<WireNbt>()?;
    dropped = dropped.saturating_add(HOVERS.text(e, &suffix)?);
    let tail = e.span(|e| {
        let rules = e.span(|e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>().map(drop)
        })?;
        let colour = if *e.read::<u8>()?.value() == 0 {
            NO_COLOUR
        } else {
            e.read::<VarInt>()?.value().0
        };
        let options = e.bytes(1)?;
        Ok((rules.bytes(), colour, *options.value()))
    })?;
    let (rules, colour, options) = *tail.value();
    e.insert(
        &affixes,
        &(RawBytes(options), RawBytes(rules), VarInt(colour)),
    )?;
    e.remove(&tail)?;
    Ok(dropped)
}

fn attributes(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let registry = Registry::named(ATTRIBUTE).ok_or(TranslateError::Internal)?;
    let attribute = Remap::new(hop.newer, hop.older, Domain::Registry(registry))
        .map_err(|_| TranslateError::Internal)?;
    let start = out.buf.len();
    let mut removed = 0u64;
    let mut kept = 0u32;
    out.edit(&mut session.edits, target::UPDATE_ATTRIBUTES, body, |e| {
        e.read::<VarInt>()?;
        let count = e.read::<VarInt>()?;
        for _ in 0..count.value().0 {
            let entry = e.span(|e| {
                let field = e.read::<VarInt>()?;
                let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
                let mapped = attribute.get(id);
                if let Some(mapped) = mapped {
                    let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
                    if mapped != field.value().0 {
                        e.replace(&field, &VarInt(mapped))?;
                    }
                }
                e.bytes(8)?;
                let modifiers = e.read::<VarInt>()?.value().0;
                for _ in 0..modifiers {
                    e.read::<&[u8]>()?;
                    e.bytes(8)?;
                    e.read::<VarInt>()?;
                }
                Ok(mapped.is_some())
            })?;
            if *entry.value() {
                kept = kept.saturating_add(1);
            } else {
                e.remove(&entry)?;
                removed = removed.saturating_add(1);
            }
        }
        e.recount(&count, kept)
    })?;
    if removed > 0 && kept == 0 {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(removed);
    }
    Ok(())
}

pub fn award_stats(
    down: &Remaps,
    edits: &mut Edits,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let entries = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let mut kept: Vec<Stat> = Vec::new();
    for _ in 0..entries {
        let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let value = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
            .map_err(|_| MALFORMED)?;
        let amount = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let stat_type = u16::try_from(kind)
            .ok()
            .and_then(StatType::from_protocol_id)
            .ok_or(MALFORMED)?;
        let mapped = match stat_type {
            StatType::Mined => down.block.get(value),
            StatType::Crafted
            | StatType::Used
            | StatType::Broken
            | StatType::PickedUp
            | StatType::Dropped => down.item.get(value),
            StatType::Killed | StatType::KilledBy => down.entity_type.get(value),
            StatType::Custom => Some(value),
        };
        let Some(id) = mapped else { continue };
        match kept
            .iter_mut()
            .find(|stat| stat.kind == kind && stat.id == id)
        {
            Some(stat) => stat.amount = stat.amount.saturating_add(amount),
            None => kept.push(Stat { kind, id, amount }),
        }
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    out.edit(edits, target, &[], |e| {
        let here = e.here();
        let entries = i32::try_from(kept.len()).map_err(|_| TranslateError::Internal)?;
        e.insert(&here, &VarInt(entries))?;
        for stat in &kept {
            let id = i32::try_from(stat.id).map_err(|_| TranslateError::Internal)?;
            e.insert(&here, &(VarInt(stat.kind), VarInt(id), VarInt(stat.amount)))?;
        }
        Ok(())
    })
}
