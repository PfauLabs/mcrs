use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_field::LpVec3;

use mcrs_minecraft_protocol_translation_773::award_stats;
use mcrs_minecraft_protocol_translation_775::command_tree;
use mcrs_minecraft_protocol_translation_776::map_sound;
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, PlayerRotation, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{FilterMask, TextPacket};

use crate::entity::velocity;
use crate::npc::TEAM;
use crate::particle;
use crate::saved::HOVERS;

const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const TEAM_OPTIONS: usize = 1;
const TEAM_RULES: usize = 3;
const TEAM_AFFIXES: usize = 2;
const EXPLOSION_CENTER: usize = 24;
const EXPLOSION_SIZE: usize = 8;
const KNOCKBACK: usize = 24;
const TELEPORT_MOTION: usize = 48;
const RELATIVE_YAW: i32 = 0x8;
const RELATIVE_PITCH: i32 = 0x10;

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
            out.edit(&mut session.edits, mapped, body, |e| {
                map_sound(e, &down.sound_event)
            })
        }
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
        source::AWARD_STATS => award_stats(hop, session, target::AWARD_STATS, body, out),
        source::COMMANDS => command_tree(hop, session, target::COMMANDS, body, out),
        source::SET_PLAYER_TEAM => {
            if team_name(body)? == TEAM {
                session.count_drop();
                return Ok(true);
            }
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
            particle::level_particles(&mut stacks, &mut session.edits, body, out)
        }
        source::PLAYER_POSITION => {
            player_position(&mut session.player_rotation, body)?;
            return Ok(false);
        }
        source::PLAYER_ROTATION => player_rotation(session, body, out),
        source::SET_DEFAULT_SPAWN_POSITION => {
            out.edit(
                &mut session.edits,
                target::SET_DEFAULT_SPAWN_POSITION,
                body,
                |e| {
                    let dimension = e.read::<&str>()?;
                    e.remove(&dimension)?;
                    e.read::<i64>()?;
                    e.read::<f32>()?;
                    let pitch = e.read::<f32>()?;
                    e.remove(&pitch)
                },
            )?;
            session.count_degraded(1);
            Ok(())
        }
        source::SET_ENTITY_MOTION => {
            out.edit(&mut session.edits, target::SET_ENTITY_MOTION, body, |e| {
                e.read::<VarInt>()?;
                let motion = e.read::<LpVec3>()?;
                e.replace(&motion, &velocity(*motion.value()))?;
                if e.rest().is_empty() {
                    Ok(())
                } else {
                    Err(MALFORMED)
                }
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

fn team_name(body: &[u8]) -> Result<&str, TranslateError> {
    let mut input = body;
    <&str>::decode(&mut input).map_err(|_| MALFORMED)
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

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    e.bytes(EXPLOSION_CENTER)?;
    let size = e.bytes(EXPLOSION_SIZE)?;
    e.remove(&size)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK)?;
    }
    particle::particle(stacks, e)?;
    map_sound(e, &down.sound_event)?;
    let list = e.span(|e| {
        let listed = e.read::<VarInt>()?.value().0;
        let rest = e.rest().len();
        e.bytes(rest)?;
        Ok(listed)
    })?;
    e.remove(&list)?;
    if *list.value() != 0 {
        stacks.count(1);
    }
    Ok(())
}

fn player_position(rotation: &mut PlayerRotation, body: &[u8]) -> Result<(), TranslateError> {
    let mut input = body;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    let (_, mut input) = input.split_at_checked(TELEPORT_MOTION).ok_or(MALFORMED)?;
    let yaw = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let pitch = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let flags = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    rotation.yaw = turned(rotation.yaw, yaw, flags, RELATIVE_YAW);
    rotation.pitch = turned(rotation.pitch, pitch, flags, RELATIVE_PITCH);
    Ok(())
}

fn turned(kept: f32, value: f32, relatives: i32, flag: i32) -> f32 {
    if relatives & flag != 0 {
        kept + value
    } else {
        value
    }
}

fn player_rotation(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let yaw = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let yaw_relative = bool::decode(&mut input).map_err(|_| MALFORMED)?;
    let pitch = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    let pitch_relative = bool::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let rotation = &mut session.player_rotation;
    let yaw_flag = if yaw_relative { RELATIVE_YAW } else { 0 };
    let pitch_flag = if pitch_relative { RELATIVE_PITCH } else { 0 };
    let relatives = yaw_flag | pitch_flag;
    rotation.yaw = turned(rotation.yaw, yaw, relatives, RELATIVE_YAW);
    rotation.pitch = turned(rotation.pitch, pitch, relatives, RELATIVE_PITCH);
    let written = (rotation.yaw, rotation.pitch);
    out.edit(&mut session.edits, target::PLAYER_ROTATION, &[], |e| {
        let here = e.here();
        e.insert(&here, &written)
    })?;
    if relatives != 0 {
        session.count_degraded(1);
    }
    Ok(())
}
