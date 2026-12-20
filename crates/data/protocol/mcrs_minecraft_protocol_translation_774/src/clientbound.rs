use alloc::string::ToString;
use alloc::vec;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::VarLong;
use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};

use mcrs_minecraft_protocol_layout::{LEVEL_PARTICLES_HEAD_775, PARTICLES_775};
use mcrs_minecraft_protocol_translation_core::ids::v774::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{
    ClockState, Editor, HopContext, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{
    FilterMask, TextPacket, add_entity, award_stats_merged, command_tree,
};
use mcrs_minecraft_protocol_translation_rules::{map_level_particles, map_particle};

use crate::body::HOVERS;
use crate::{entity, stack};
use mcrs_minecraft_protocol_translation_core::registry_ids::v775::entity_type::FALLING_BLOCK;

const SPECTATOR: u8 = 3;
const CHANGE_GAME_MODE: u8 = 3;
const LOGIN_FLAGS: usize = 3;
const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const TEAM_OPTIONS: usize = 1;
const TEAM_RULES: usize = 3;
const TEAM_AFFIXES: usize = 2;
const EXPLOSION_HEAD: usize = 32;
const KNOCKBACK: usize = 24;
const BLOCK_PARTICLE_FACTORS: usize = 8;

const TEXT: &str = "text";
const TRANSLATE: &str = "translate";
const EXTRA: &str = "extra";
const LOW_DISK_SPACE: &str = "chunk.toast.lowDiskSpace";
const LOW_DISK_SPACE_DESCRIPTION: &str = "chunk.toast.lowDiskSpace.description";
const SEPARATOR: &str = " ";

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = &hop.down;
    let written = match id {
        source::LOGIN => {
            session.spectator = login_game_mode(body)? == SPECTATOR;
            return Ok(false);
        }
        source::RESPAWN => {
            session.spectator = respawn_game_mode(body)? == SPECTATOR;
            return Ok(false);
        }
        source::GAME_EVENT => {
            game_event(session, body)?;
            return Ok(false);
        }
        source::SET_TIME => set_time(session, body, out),
        source::GAME_RULE_VALUES => {
            session.count_drop();
            Ok(())
        }
        source::LOW_DISK_SPACE_WARNING => low_disk_space(session, body, out),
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
        source::AWARD_STATS => award_stats_merged(
            down,
            &mut session.edits,
            &mut session.scratch,
            target::AWARD_STATS,
            body,
            out,
            Some,
        ),
        source::COMMANDS => command_tree(hop, session, target::COMMANDS, body, out),
        source::ADD_ENTITY => add_entity(
            down,
            &mut session.edits,
            target::ADD_ENTITY,
            FALLING_BLOCK,
            body,
            out,
        ),
        source::SET_ENTITY_DATA => entity::entity_data(hop, session, body, out),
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
                LEVEL_PARTICLES_HEAD_775,
                body,
                out,
                |stacks, e| map_particle(stacks, e, &PARTICLES_775, stack::template_down),
            )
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

fn login_game_mode(body: &[u8]) -> Result<u8, TranslateError> {
    let mut input = body;
    i32::decode(&mut input).map_err(|_| MALFORMED)?;
    bool::decode(&mut input).map_err(|_| MALFORMED)?;
    let dimensions = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    for _ in 0..dimensions {
        <&[u8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    for _ in 0..LOGIN_FLAGS {
        VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    for _ in 0..LOGIN_FLAGS {
        bool::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    respawn_game_mode(input)
}

fn respawn_game_mode(body: &[u8]) -> Result<u8, TranslateError> {
    let mut input = body;
    VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    <&[u8]>::decode(&mut input).map_err(|_| MALFORMED)?;
    i64::decode(&mut input).map_err(|_| MALFORMED)?;
    u8::decode(&mut input).map_err(|_| MALFORMED)
}

fn game_event(session: &mut SessionState, body: &[u8]) -> Result<(), TranslateError> {
    let mut input = body;
    let event = u8::decode(&mut input).map_err(|_| MALFORMED)?;
    let value = f32::decode(&mut input).map_err(|_| MALFORMED)?;
    if event == CHANGE_GAME_MODE {
        session.spectator = value == f32::from(SPECTATOR);
    }
    Ok(())
}

fn set_time(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let game_time = i64::decode(&mut input).map_err(|_| MALFORMED)?;
    let clocks = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let session_clock = session.writer_facts.get().clock;
    let clock = &mut session.world_clock;
    for _ in 0..clocks {
        let id = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let total = VarLong::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let partial = f32::decode(&mut input).map_err(|_| MALFORMED)?;
        let rate = f32::decode(&mut input).map_err(|_| MALFORMED)?;
        if id == session_clock {
            clock.state = Some(ClockState {
                game_time,
                total,
                partial,
                rate,
            });
        }
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let (day_time, advances) = match clock.state {
        Some(state) => (day_time(state, game_time), state.rate > 0.0),
        None => (clock.day_time, false),
    };
    clock.day_time = day_time;
    out.edit(&mut session.edits, target::SET_TIME, &[], |e| {
        let here = e.here();
        e.insert(&here, &(game_time, day_time, advances))
    })
}

fn day_time(state: ClockState, game_time: i64) -> i64 {
    let elapsed = game_time.wrapping_sub(state.game_time) as f64;
    let exact = state.total as f64 + f64::from(state.partial) + f64::from(state.rate) * elapsed;
    let truncated = exact as i64;
    if (truncated as f64) > exact {
        truncated.saturating_sub(1)
    } else {
        truncated
    }
}

fn low_disk_space(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    if !body.is_empty() {
        return Err(MALFORMED);
    }
    let part = |key: &str, value: &str| {
        let mut part = NbtCompound::new();
        part.put_string(key, value.to_string());
        NbtTag::Compound(part)
    };
    let mut content = NbtCompound::new();
    content.put_string(TEXT, alloc::string::String::new());
    content.put_list(
        EXTRA,
        vec![
            part(TRANSLATE, LOW_DISK_SPACE),
            part(TEXT, SEPARATOR),
            part(TRANSLATE, LOW_DISK_SPACE_DESCRIPTION),
        ],
    );
    out.edit(&mut session.edits, target::SYSTEM_CHAT, &[], |e| {
        let here = e.here();
        e.insert(&here, &(NbtTag::Compound(content), false))
    })?;
    session.count_emulation();
    Ok(())
}

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    e.bytes(EXPLOSION_HEAD)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK)?;
    }
    map_particle(stacks, e, &PARTICLES_775, stack::template_down)?;
    map_sound(e, &down.sound_event)?;
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        map_particle(stacks, e, &PARTICLES_775, stack::template_down)?;
        e.bytes(BLOCK_PARTICLE_FACTORS)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}
