use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::{Decode, VarInt, VarLong};

use mcrs_minecraft_protocol_layout::{LEVEL_PARTICLES_HEAD_774, PARTICLES_774};
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Records, Remap, SessionState, TranslateError, mob_effect,
};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::command_tree;
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{FilterMask, TextPacket, award_stats_round_trip};
use mcrs_minecraft_protocol_translation_rules::{map_level_particles, map_particle};

use crate::saved::HOVERS;
use crate::stack;

const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const TEAM_OPTIONS: usize = 1;
const TEAM_RULES: usize = 3;
const TEAM_AFFIXES: usize = 2;
const EXPLOSION_HEAD: usize = 32;
const KNOCKBACK: usize = 24;
const BLOCK_PARTICLE_FACTORS: usize = 8;
const BORDER_HEAD: usize = 32;
const BORDER_SIZES: usize = 16;
const MILLISECONDS_PER_TICK: i64 = 50;
const TICKS_PER_SECOND: i32 = 20;

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = &hop.down;
    let written = match id {
        source::SOUND | source::SOUND_ENTITY => {
            let mapped = if id == source::SOUND {
                target::SOUND
            } else {
                target::SOUND_ENTITY
            };
            let degraded = direct_sound(&down.sound_event, body)?;
            out.edit(&mut session.edits, mapped, body, |e| {
                map_sound(e, &down.sound_event)
            })?;
            session.count_degraded(degraded);
            Ok(())
        }
        source::EXPLODE => {
            let mut degraded = 0u64;
            let mut stacks = Stacks::new(
                &hop.down,
                &session.writer_facts.get().holder_ids,
                &mut session.counters.degraded,
            );
            out.edit(&mut session.edits, target::EXPLODE, body, |e| {
                degraded = explosion(&mut stacks, e)?;
                Ok(())
            })?;
            session.count_degraded(degraded);
            Ok(())
        }
        source::AWARD_STATS => award_stats_round_trip(hop, session, target::AWARD_STATS, body, out),
        source::COMMANDS => command_tree(hop, session, target::COMMANDS, body, out),
        source::SET_PLAYER_TEAM => {
            let mut degraded = 0u64;
            out.edit(&mut session.edits, target::SET_PLAYER_TEAM, body, |e| {
                degraded = team(e)?;
                Ok(())
            })?;
            session.count_degraded(degraded);
            Ok(())
        }
        source::LEVEL_PARTICLES => {
            let mut stacks = Stacks::new(
                &hop.down,
                &session.writer_facts.get().holder_ids,
                &mut session.counters.degraded,
            );
            map_level_particles(
                &mut stacks,
                &mut session.edits,
                target::LEVEL_PARTICLES,
                LEVEL_PARTICLES_HEAD_774,
                body,
                out,
                |stacks, e| map_particle(stacks, e, &PARTICLES_774, stack::down),
            )
        }
        source::INITIALIZE_BORDER => {
            let mut degraded = false;
            out.edit(&mut session.edits, target::INITIALIZE_BORDER, body, |e| {
                e.bytes(BORDER_HEAD)?;
                lerp_time(e)?;
                e.read::<VarInt>()?;
                e.read::<VarInt>()?;
                degraded = warning_time(e)?;
                Ok(())
            })?;
            session.count_degraded(u64::from(degraded));
            Ok(())
        }
        source::SET_BORDER_LERP_SIZE => out.edit(
            &mut session.edits,
            target::SET_BORDER_LERP_SIZE,
            body,
            |e| {
                e.bytes(BORDER_SIZES)?;
                lerp_time(e)
            },
        ),
        source::SET_BORDER_WARNING_DELAY => {
            let mut degraded = false;
            out.edit(
                &mut session.edits,
                target::SET_BORDER_WARNING_DELAY,
                body,
                |e| {
                    degraded = warning_time(e)?;
                    Ok(())
                },
            )?;
            session.count_degraded(u64::from(degraded));
            Ok(())
        }
        source::UPDATE_MOB_EFFECT => {
            out.edit(&mut session.edits, target::UPDATE_MOB_EFFECT, body, |e| {
                mob_effect(e, down)
            })
        }
        source::REMOVE_MOB_EFFECT => {
            out.edit(&mut session.edits, target::REMOVE_MOB_EFFECT, body, |e| {
                mob_effect(e, down)
            })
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

fn direct_sound(remap: &Remap, body: &[u8]) -> Result<u64, TranslateError> {
    let mut input = body;
    let holder = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let Some(id) = holder.checked_sub(1).and_then(|id| u32::try_from(id).ok()) else {
        return Ok(0);
    };
    Ok(u64::from(remap.get(id).is_none()))
}

fn team(e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    e.read::<&[u8]>()?;
    let method = *e.read::<u8>()?.value();
    if method != TEAM_ADD && method != TEAM_CHANGE {
        return Ok(0);
    }
    let name = e.read::<WireNbt>()?;
    let mut degraded = HOVERS.text(e, &name)?;
    e.bytes(TEAM_OPTIONS)?;
    for _ in 0..TEAM_RULES {
        e.read::<VarInt>()?;
    }
    for _ in 0..TEAM_AFFIXES {
        let affix = e.read::<WireNbt>()?;
        degraded = degraded.saturating_add(HOVERS.text(e, &affix)?);
    }
    Ok(degraded)
}

fn lerp_time(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let time = e.read::<VarLong>()?;
    let milliseconds = time.value().0.saturating_mul(MILLISECONDS_PER_TICK);
    e.replace(&time, &VarLong(milliseconds))
}

fn warning_time(e: &mut Editor<'_, '_>) -> Result<bool, TranslateError> {
    let time = e.read::<VarInt>()?;
    let ticks = time.value().0;
    let seconds = ticks
        .saturating_add(TICKS_PER_SECOND / 2)
        .checked_div_euclid(TICKS_PER_SECOND)
        .ok_or(TranslateError::Internal)?;
    e.replace(&time, &VarInt(seconds))?;
    Ok(ticks.checked_rem_euclid(TICKS_PER_SECOND) != Some(0))
}

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    let down = stacks.remaps();
    e.bytes(EXPLOSION_HEAD)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK)?;
    }
    map_particle(stacks, e, &PARTICLES_774, stack::down)?;
    let degraded = direct_sound(&down.sound_event, e.rest())?;
    map_sound(e, &down.sound_event)?;
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        map_particle(stacks, e, &PARTICLES_774, stack::down)?;
        e.bytes(BLOCK_PARTICLE_FACTORS)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(degraded)
}
