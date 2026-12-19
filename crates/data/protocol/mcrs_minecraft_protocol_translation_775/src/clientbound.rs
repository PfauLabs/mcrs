use alloc::vec::Vec;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol_translation_776::map_sound;
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Domain, FilterMask, HopContext, MALFORMED, Records, Registry, Remap, Remaps,
    SessionState, TextPacket, TranslateError, read_var_int,
};

use crate::body::HOVERS;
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
        source::LOGIN => login(body, out),
        source::SOUND => out.rewrite(target::SOUND, body, |c| map_sound(c, &down.sound_event)),
        source::SOUND_ENTITY => out.rewrite(target::SOUND_ENTITY, body, |c| {
            map_sound(c, &down.sound_event)
        }),
        source::EXPLODE => {
            let mut stacks = stacks(hop, session);
            out.rewrite(target::EXPLODE, body, |c| explosion(&mut stacks, c))
        }
        source::SET_PLAYER_TEAM => {
            let mut degraded = 0u64;
            out.rewrite(target::SET_PLAYER_TEAM, body, |c| {
                degraded = team(c)?;
                Ok(())
            })?;
            session.count_degraded(degraded);
            Ok(())
        }
        source::UPDATE_ATTRIBUTES => attributes(hop, session, body, out),
        source::AWARD_STATS => award_stats(down, body, out),
        source::COMMANDS => commands::down(hop, session, body, out),
        source::ADD_ENTITY => entity::add_entity(down, body, out),
        source::SET_ENTITY_DATA => entity::entity_data(hop, session, body, out),
        source::ENTITY_EVENT => return entity::entity_event(hop, session, body, out),
        source::LEVEL_PARTICLES => particle::level_particles(&mut stacks(hop, session), body, out),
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
            let Some(degraded) = HOVERS.rewrite(out, target, layout, body)? else {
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

fn stacks<'s>(hop: &'s HopContext, session: &'s mut SessionState) -> Stacks<'s> {
    Stacks::new(
        &hop.down,
        &session.holder_ids,
        &mut session.counters.degraded,
    )
}

fn login(body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    let (secure_chat, rest) = body.split_last().ok_or(MALFORMED)?;
    let (_, head) = rest.split_last().ok_or(MALFORMED)?;
    out.packet(target::LOGIN, |buf| {
        buf.put(head)?;
        buf.put(&[*secure_chat])?;
        Ok(())
    })
}

fn explosion(stacks: &mut Stacks<'_>, c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    c.bytes(32)?;
    if c.array::<1>()? != [0] {
        c.bytes(24)?;
    }
    particle::particle(stacks, c)?;
    map_sound(c, &down.sound_event)?;
    let block_particles = c.var_int()?;
    for _ in 0..block_particles {
        particle::particle(stacks, c)?;
        c.bytes(8)?;
        c.var_int()?;
    }
    if !c.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

fn team(c: &mut Cursor<'_, '_>) -> Result<u64, TranslateError> {
    c.string()?;
    let [method] = c.array()?;
    if method != TEAM_ADD && method != TEAM_CHANGE {
        return Ok(0);
    }
    let mut dropped = HOVERS.text(c)?;
    let affixes = c.mark();
    dropped = dropped.saturating_add(HOVERS.text(c)?);
    dropped = dropped.saturating_add(HOVERS.text(c)?);
    let rules = c.mark();
    c.var_int()?;
    c.var_int()?;
    let at = c.at();
    let colour = if c.array::<1>()? == [0] {
        NO_COLOUR
    } else {
        c.var_int()?
    };
    c.cut(at)?;
    c.put_encoded(&VarInt(colour))?;
    let options = c.mark();
    c.bytes(1)?;
    c.insert(rules, options)?;
    c.insert(affixes, rules)?;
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
    out.rewrite(target::UPDATE_ATTRIBUTES, body, |c| {
        c.var_int()?;
        let count_at = c.mark();
        let count = c.var_int()?;
        for _ in 0..count {
            let at = c.at();
            let id = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
            let mapped = attribute.get(id);
            if let Some(mapped) = mapped {
                c.cut(at)?;
                c.put_encoded(&VarInt(
                    i32::try_from(mapped).map_err(|_| TranslateError::Internal)?,
                ))?;
            }
            c.bytes(8)?;
            let modifiers = c.var_int()?;
            for _ in 0..modifiers {
                c.string()?;
                c.bytes(8)?;
                c.var_int()?;
            }
            if mapped.is_some() {
                kept = kept.saturating_add(1);
            } else {
                c.cut(at)?;
                removed = removed.saturating_add(1);
            }
        }
        c.set_var_int(count_at, kept)
    })?;
    if removed > 0 && kept == 0 {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(removed);
    }
    Ok(())
}

fn award_stats(down: &Remaps, body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    let mut input = body;
    let entries = read_var_int(&mut input)?;
    let mut kept: Vec<Stat> = Vec::new();
    for _ in 0..entries {
        let kind = read_var_int(&mut input)?;
        let value = u32::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
        let amount = read_var_int(&mut input)?;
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
    out.packet(target::AWARD_STATS, |buf| {
        buf.put_encoded(&VarInt(
            i32::try_from(kept.len()).map_err(|_| TranslateError::Internal)?,
        ))?;
        for stat in &kept {
            buf.put_encoded(&VarInt(stat.kind))?;
            buf.put_encoded(&VarInt(
                i32::try_from(stat.id).map_err(|_| TranslateError::Internal)?,
            ))?;
            buf.put_encoded(&VarInt(stat.amount))?;
        }
        Ok(())
    })
}
