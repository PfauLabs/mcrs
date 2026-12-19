use mcrs_minecraft_protocol::VarInt;

use crate::data::registry_ids::v778 as registry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol::wire::MAX_NESTING;
use mcrs_minecraft_protocol::{Decode, VarLong};
use mcrs_minecraft_recipe_key::recipe_display_keys::RecipeDisplayType;
use mcrs_minecraft_recipe_key::slot_display_keys::SlotDisplayType;

use crate::stack::{cost_down, stack_down, template_down};
use mcrs_minecraft_protocol_translation_core::Remaps;
use mcrs_minecraft_protocol_translation_core::ids::v777::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::ids::v778::play_clientbound as source;
use mcrs_minecraft_protocol_translation_core::{BudgetKind, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_core::{
    Cursor, FilterMask, HopContext, Records, SessionState, TextPacket, read_array, read_var_int,
};

use crate::configuration::{HOVERS, transfer};

const INTENTIONALLY_EMPTY_777: i32 = 1119;

const ZOMBIE_FAMILY: [u32; 5] = [
    registry::entity_type::ZOMBIE,
    registry::entity_type::HUSK,
    registry::entity_type::DROWNED,
    registry::entity_type::ZOMBIFIED_PIGLIN,
    registry::entity_type::ZOMBIE_VILLAGER,
];

const FROSTBITE_CONVERSION_INDEX: u8 = 19;
const ENTITY_DATA_END: u8 = 0xFF;
const MORE_EQUIPMENT: u8 = 0x80;
const KNOCKBACK_CENTER: [f64; 3] = [0.0, 10_000_000.0, 0.0];
const AIR_STATE: u32 = 0;
const MERCHANT_OFFER_TAIL: usize = 25;
const ADVANCEMENT_BACKGROUND: i32 = 1;
const ADVANCEMENT_TAIL: usize = 9;

#[derive(Clone, Copy)]
enum Value {
    Fixed(usize),
    OptionalFixed(usize),
    VarInt,
    VarInts(usize),
    VarLong,
    String,
    Text,
    OptionalText,
    Stack,
    BlockState,
    OptionalBlockState,
    Particle,
    Particles,
    OptionalGlobalPos,
    Profile,
}

static ENTITY_DATA_SERIALIZERS: [Value; 44] = [
    Value::Fixed(1),
    Value::VarInt,
    Value::VarLong,
    Value::Fixed(4),
    Value::String,
    Value::Text,
    Value::OptionalText,
    Value::Stack,
    Value::Fixed(1),
    Value::Fixed(12),
    Value::Fixed(8),
    Value::OptionalFixed(8),
    Value::VarInt,
    Value::OptionalFixed(16),
    Value::BlockState,
    Value::OptionalBlockState,
    Value::Particle,
    Value::Particles,
    Value::VarInts(3),
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::OptionalGlobalPos,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::VarInt,
    Value::Fixed(12),
    Value::Fixed(16),
    Value::Profile,
    Value::VarInt,
    Value::VarInt,
];

#[derive(Clone, Copy)]
enum Container {
    Content,
    Slot,
    Data,
    Close,
}

fn lossy(
    session: &mut SessionState,
    out: &mut Records<'_>,
    target: i32,
    body: &[u8],
    rule: impl FnOnce(&mut Cursor<'_, '_>, &mut u64) -> Result<(), TranslateError>,
) -> Result<bool, TranslateError> {
    let degraded = &mut session.counters.degraded;
    out.rewrite(target, body, |c| rule(c, degraded))
        .map(|()| true)
}

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let down = hop.down;
    match id {
        source::LOGIN => login(session, body, out),
        source::RESPAWN => out
            .rewrite(target::RESPAWN, body, |c| {
                spawn_info(session.hashed_seed.unwrap_or(0), c)
            })
            .map(|()| true),
        source::ENTITY_POSITION_SYNC => position_sync(body, out),
        source::MOVE_ENTITY_POS => relative_move(target::MOVE_ENTITY_POS, body, out),
        source::MOVE_ENTITY_POS_ROT => relative_move(target::MOVE_ENTITY_POS_ROT, body, out),
        source::EXPLODE => lossy(session, out, target::EXPLODE, body, |c, lost| {
            explosion(&down, c, lost)
        }),
        source::TRANSFER => transfer(session, target::TRANSFER, body, out),
        source::UPDATE_MOB_EFFECT => mob_effect(&down, target::UPDATE_MOB_EFFECT, body, out),
        source::REMOVE_MOB_EFFECT => mob_effect(&down, target::REMOVE_MOB_EFFECT, body, out),
        source::SOUND => out
            .rewrite(target::SOUND, body, |c| sound(&down, c))
            .map(|()| true),
        source::SOUND_ENTITY => out
            .rewrite(target::SOUND_ENTITY, body, |c| sound(&down, c))
            .map(|()| true),
        source::LEVEL_PARTICLES => lossy(session, out, target::LEVEL_PARTICLES, body, |c, lost| {
            particle(&down, c, lost)
        }),
        source::SET_CURSOR_ITEM => lossy(session, out, target::SET_CURSOR_ITEM, body, |c, lost| {
            stack_down(&down, c, lost)
        }),
        source::SET_PLAYER_INVENTORY => lossy(
            session,
            out,
            target::SET_PLAYER_INVENTORY,
            body,
            |c, lost| {
                c.var_int()?;
                stack_down(&down, c, lost)
            },
        ),
        source::SET_EQUIPMENT => lossy(session, out, target::SET_EQUIPMENT, body, |c, lost| {
            equipment(&down, c, lost)
        }),
        source::MERCHANT_OFFERS => lossy(session, out, target::MERCHANT_OFFERS, body, |c, lost| {
            merchant_offers(&down, c, lost)
        }),
        source::UPDATE_RECIPES => lossy(session, out, target::UPDATE_RECIPES, body, |c, lost| {
            recipes(&down, c, lost)
        }),
        source::RECIPE_BOOK_ADD => lossy(session, out, target::RECIPE_BOOK_ADD, body, |c, lost| {
            recipe_book_add(&down, c, lost)
        }),
        source::UPDATE_ADVANCEMENTS => lossy(
            session,
            out,
            target::UPDATE_ADVANCEMENTS,
            body,
            |c, lost| advancements(&down, c, lost),
        ),
        source::AWARD_STATS => award_stats(hop, session, body, out),
        source::PLACE_GHOST_RECIPE => {
            lossy(session, out, target::PLACE_GHOST_RECIPE, body, |c, lost| {
                c.var_int()?;
                recipe_display(&down, c, lost)
            })
        }
        source::DEBUG_BLOCK_VALUE
        | source::DEBUG_CHUNK_VALUE
        | source::DEBUG_ENTITY_VALUE
        | source::DEBUG_EVENT => {
            session.count_drop();
            Ok(true)
        }
        _ => {
            let Some((target, layout)) = text_packet(id) else {
                return Ok(false);
            };
            let Some(degraded) = HOVERS.rewrite(out, target, layout, body)? else {
                return Ok(false);
            };
            session.count_degraded(degraded);
            Ok(true)
        }
    }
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
        source::DISGUISED_CHAT => (target::DISGUISED_CHAT, TextPacket::DisguisedChat),
        source::SET_PLAYER_TEAM => (target::SET_PLAYER_TEAM, TextPacket::Team),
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
            TextPacket::PlayerChat(FilterMask::Bytes),
        ),
        _ => return None,
    };
    Some(packet)
}

pub(crate) fn is_session(id: i32) -> bool {
    matches!(
        id,
        source::ADD_ENTITY
            | source::ADD_ENTITY_MOTION
            | source::CONTAINER_CLOSE
            | source::CONTAINER_SET_CONTENT
            | source::CONTAINER_SET_DATA
            | source::CONTAINER_SET_SLOT
            | source::OPEN_SCREEN
            | source::REMOVE_ENTITIES
            | source::SET_ENTITY_DATA
    )
}

pub(crate) fn session(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    match id {
        source::ADD_ENTITY => {
            let down = hop.down;
            let mut spawned = (0, 0);
            out.rewrite(target::ADD_ENTITY, body, |c| {
                spawned = add_entity(&down, c)?;
                Ok(())
            })?;
            track_entity(session, spawned)?;
            Ok(true)
        }
        source::ADD_ENTITY_MOTION => knockback(hop, session, body, out),
        source::OPEN_SCREEN => open_screen(hop, session, body, out),
        source::CONTAINER_SET_CONTENT => container(hop, session, Container::Content, body, out),
        source::CONTAINER_SET_SLOT => container(hop, session, Container::Slot, body, out),
        source::CONTAINER_SET_DATA => container(hop, session, Container::Data, body, out),
        source::CONTAINER_CLOSE => container(hop, session, Container::Close, body, out),
        source::REMOVE_ENTITIES => {
            let mut input = body;
            let count = read_var_int(&mut input)?;
            for _ in 0..count {
                let entity = read_var_int(&mut input)?;
                session.entities.remove(&entity);
            }
            Ok(false)
        }
        source::SET_ENTITY_DATA => entity_data(hop, session, body, out),
        _ => Ok(false),
    }
}

fn login(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let seed = session.hashed_seed.unwrap_or(0);
    out.rewrite(target::LOGIN, body, |c| {
        c.bytes(5)?;
        let dimensions = c.var_int()?;
        for _ in 0..dimensions {
            c.string()?;
        }
        for _ in 0..3 {
            c.var_int()?;
        }
        c.bytes(3)?;
        spawn_info(seed, c)
    })
    .map(|()| true)
}

fn spawn_info(seed: i64, c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    c.var_int()?;
    c.string()?;
    c.put(&seed.to_be_bytes())?;
    c.bytes(2)?;
    c.put(&[u8::from(false)])
}

fn position_sync(body: &[u8], out: &mut Records<'_>) -> Result<bool, TranslateError> {
    let mut entity = 0;
    let mut head_yaw = 0.0;
    out.rewrite(target::ENTITY_POSITION_SYNC, body, |c| {
        entity = c.var_int()?;
        match c.var_int()? {
            0 => {
                c.bytes(24)?;
            }
            1 => {
                let steps = c.var_int()?;
                for _ in 0..steps {
                    c.bytes(24)?;
                    c.var_int()?;
                }
                let at = c.at();
                c.bytes(1)?;
                c.cut(at)?;
            }
            _ => return Err(MALFORMED),
        }
        c.bytes(8)?;
        let at = c.at();
        head_yaw = f32::from_be_bytes(c.array()?);
        c.cut(at)
    })?;
    out.packet(target::ROTATE_HEAD, |buf| {
        buf.put_encoded(&VarInt(entity))?;
        buf.put(&[packed_angle(head_yaw)])?;
        Ok(())
    })?;
    Ok(true)
}

fn packed_angle(degrees: f32) -> u8 {
    (degrees * 256.0 / 360.0).floor() as i32 as u8
}

fn relative_move(id: i32, body: &[u8], out: &mut Records<'_>) -> Result<bool, TranslateError> {
    let mut input = body;
    read_var_int(&mut input)?;
    let properties = read_var_int(&mut input)?;
    if (properties as u32 >> 1) as i32 <= 0 {
        return Ok(false);
    }
    out.rewrite(id, body, |c| {
        c.var_int()?;
        c.var_int()?;
        let at = c.at();
        c.bytes(1)?;
        c.cut(at)
    })
    .map(|()| true)
}

fn explosion(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    c.bytes(32)?;
    c.put(&[u8::from(false)])?;
    let at = c.at();
    let [particle_flag] = c.array()?;
    c.cut(at)?;
    if particle_flag != 0 {
        particle(down, c, degraded)?;
    } else {
        empty_particle(down, c)?;
    }
    let at = c.at();
    let [sound_flag] = c.array()?;
    c.cut(at)?;
    let sound_present = sound_flag != 0;
    if sound_present {
        sound(down, c)?;
    } else {
        c.put_encoded(&VarInt(INTENTIONALLY_EMPTY_777 + 1))?;
    }
    let block_particles = c.var_int()?;
    for _ in 0..block_particles {
        particle(down, c, degraded)?;
        c.bytes(8)?;
        c.var_int()?;
    }
    if !c.rest().is_empty() {
        return Err(MALFORMED);
    }
    c.put(&[u8::from(sound_present)])
}

fn knockback(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = read_var_int(&mut input)?;
    if session.player != Some(entity) {
        session.count_drop();
        return Ok(true);
    }
    let knockback = lp_vec3(&mut input)?;
    let down = hop.down;
    out.packet(target::EXPLODE, |buf| {
        for value in KNOCKBACK_CENTER {
            buf.put(&value.to_be_bytes())?;
        }
        buf.put(&0.0f32.to_be_bytes())?;
        buf.put(&0i32.to_be_bytes())?;
        buf.put(&[u8::from(true)])?;
        for value in knockback {
            buf.put(&value.to_be_bytes())?;
        }
        empty_particle(&down, buf)?;
        buf.put_encoded(&VarInt(INTENTIONALLY_EMPTY_777 + 1))?;
        buf.put_encoded(&VarInt(0))?;
        buf.put(&[u8::from(false)])?;
        Ok(())
    })?;
    session.count_emulation();
    Ok(true)
}

fn empty_particle(down: &Remaps, out: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    out.put_encoded(&VarInt(
        down.particle_type.wire(registry::particle_type::BLOCK)?,
    ))?;
    out.put_encoded(&VarInt(down.block_state.wire(AIR_STATE)?))
}

fn lp_vec3(input: &mut &[u8]) -> Result<[f64; 3], TranslateError> {
    let [low] = read_array(input)?;
    let low = u64::from(low);
    if low == 0 {
        return Ok([0.0; 3]);
    }
    let [middle] = read_array(input)?;
    let middle = u64::from(middle);
    let high = u64::from(u32::from_be_bytes(read_array(input)?));
    let packed = high << 16 | middle << 8 | low;
    let mut scale = low & 3;
    if low & 4 != 0 {
        scale |= u64::from(read_var_int(input)? as u32) << 2;
    }
    let scale = scale as f64;
    Ok([3, 18, 33].map(|shift| {
        let quantized = ((packed >> shift) & 32767) as f64;
        (quantized.min(32766.0) * 2.0 / 32766.0 - 1.0) * scale
    }))
}

fn skip_lp_vec3(c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let [low] = c.array()?;
    if low == 0 {
        return Ok(());
    }
    c.bytes(5)?;
    if low & 4 != 0 {
        c.var_int()?;
    }
    Ok(())
}

fn mob_effect(
    down: &Remaps,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    out.rewrite(id, body, |c| {
        c.var_int()?;
        c.map_var_int(&down.mob_effect).map(drop)
    })
    .map(|()| true)
}

fn sound(down: &Remaps, c: &mut Cursor<'_, '_>) -> Result<(), TranslateError> {
    let at = c.at();
    let holder = c.var_int()?;
    if holder == 0 {
        c.string()?;
        if c.array::<1>()? != [0] {
            c.bytes(4)?;
        }
        return Ok(());
    }
    c.cut(at)?;
    let id = u32::try_from(holder.wrapping_sub(1)).map_err(|_| MALFORMED)?;
    c.put_sound_holder(&down.sound_event, id)
}

fn particle(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let at = c.at();
    let id = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
    c.cut(at)?;
    c.put_encoded(&VarInt(down.particle_type.wire(id)?))?;
    let kind = u16::try_from(id)
        .ok()
        .and_then(ParticleType::from_protocol_id)
        .ok_or(MALFORMED)?;
    match kind {
        ParticleType::Block
        | ParticleType::BlockMarker
        | ParticleType::FallingDust
        | ParticleType::DustPillar
        | ParticleType::BlockCrumble => c.map_var_int(&down.block_state).map(drop),
        ParticleType::Item => stack_down(down, c, degraded),
        ParticleType::CurrentDown | ParticleType::BubbleColumnUp => {
            let at = c.at();
            c.bytes(4)?;
            c.cut(at)
        }
        ParticleType::Geyser
        | ParticleType::GeyserPlume
        | ParticleType::DragonBreath
        | ParticleType::EntityEffect
        | ParticleType::TintedLeaves
        | ParticleType::Flash
        | ParticleType::SculkCharge => c.bytes(4).map(drop),
        ParticleType::GeyserBase
        | ParticleType::GeyserPoof
        | ParticleType::Dust
        | ParticleType::Effect
        | ParticleType::InstantEffect => c.bytes(8).map(drop),
        ParticleType::DustColorTransition => c.bytes(12).map(drop),
        ParticleType::Shriek => c.var_int().map(drop),
        ParticleType::Vibration => {
            match c.var_int()? {
                0 => {
                    c.bytes(8)?;
                }
                1 => {
                    c.var_int()?;
                    c.bytes(4)?;
                }
                _ => return Err(MALFORMED),
            }
            c.var_int().map(drop)
        }
        ParticleType::Trail => {
            c.bytes(28)?;
            c.var_int().map(drop)
        }
        _ => Ok(()),
    }
}

fn award_stats(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let (down, up) = (hop.down, hop.up);
    let mut removed = 0u64;
    out.packet(target::AWARD_STATS, |buf| {
        let mut input = body;
        let entries = read_var_int(&mut input)?;
        let mark = buf.mark();
        buf.put_encoded(&VarInt(0))?;
        let mut count = 0u32;
        for _ in 0..entries {
            let stat_type = read_var_int(&mut input)?;
            let value = u32::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
            let amount = read_var_int(&mut input)?;
            let kind = u16::try_from(stat_type)
                .ok()
                .and_then(StatType::from_protocol_id)
                .ok_or(MALFORMED)?;
            let remaps = match kind {
                StatType::Mined => Some((down.block, up.block)),
                StatType::Crafted
                | StatType::Used
                | StatType::Broken
                | StatType::PickedUp
                | StatType::Dropped => Some((down.item, up.item)),
                StatType::Killed | StatType::KilledBy => Some((down.entity_type, up.entity_type)),
                StatType::Custom => None,
            };
            let mapped = match remaps {
                None => Some(value),
                Some((down, up)) => down
                    .get(value)
                    .filter(|target| up.get(*target) == Some(value)),
            };
            let Some(mapped) = mapped else {
                removed = removed.saturating_add(1);
                continue;
            };
            buf.put_encoded(&VarInt(stat_type))?;
            buf.put_encoded(&VarInt(
                i32::try_from(mapped).map_err(|_| TranslateError::Internal)?,
            ))?;
            buf.put_encoded(&VarInt(amount))?;
            count = count.saturating_add(1);
        }
        if !input.is_empty() {
            return Err(MALFORMED);
        }
        buf.set_var_int(mark, count)
    })?;
    session.count_degraded(removed);
    Ok(true)
}

fn open_screen(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let window = read_var_int(&mut input)?;
    let menu = u32::try_from(read_var_int(&mut input)?).map_err(|_| MALFORMED)?;
    let Some(mapped) = hop.down.menu.get(menu) else {
        if !session.jukebox_windows.contains(&window) {
            session.jukebox_windows.push(window);
        }
        session.count_drop();
        return Ok(true);
    };
    session.jukebox_windows.retain(|open| *open != window);
    let mut degraded = 0u64;
    out.rewrite(target::OPEN_SCREEN, body, |c| {
        c.var_int()?;
        let at = c.at();
        c.var_int()?;
        c.cut(at)?;
        c.put_encoded(&VarInt(
            i32::try_from(mapped).map_err(|_| TranslateError::Internal)?,
        ))?;
        degraded = HOVERS.text(c)?;
        Ok(())
    })?;
    session.count_degraded(degraded);
    Ok(true)
}

fn container(
    hop: &HopContext,
    session: &mut SessionState,
    kind: Container,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let window = read_var_int(&mut &body[..])?;
    if session.jukebox_windows.contains(&window) {
        if let Container::Close = kind {
            session.jukebox_windows.retain(|open| *open != window);
        }
        session.count_drop();
        return Ok(true);
    }
    let down = hop.down;
    let degraded = &mut session.counters.degraded;
    match kind {
        Container::Content => out
            .rewrite(target::CONTAINER_SET_CONTENT, body, |c| {
                c.var_int()?;
                c.var_int()?;
                let slots = c.var_int()?;
                for _ in 0..slots {
                    stack_down(&down, c, degraded)?;
                }
                stack_down(&down, c, degraded)
            })
            .map(|()| true),
        Container::Slot => out
            .rewrite(target::CONTAINER_SET_SLOT, body, |c| {
                c.var_int()?;
                c.var_int()?;
                c.bytes(2)?;
                stack_down(&down, c, degraded)
            })
            .map(|()| true),
        Container::Data | Container::Close => Ok(false),
    }
}

fn equipment(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    c.var_int()?;
    loop {
        let [slot] = c.array()?;
        stack_down(down, c, degraded)?;
        if slot & MORE_EQUIPMENT == 0 {
            return Ok(());
        }
    }
}

fn add_entity(down: &Remaps, c: &mut Cursor<'_, '_>) -> Result<(i32, u32), TranslateError> {
    let entity = c.var_int()?;
    c.bytes(16)?;
    let at = c.at();
    let kind = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
    let mapped = down.entity_type.wire(kind)?;
    c.cut(at)?;
    c.put_encoded(&VarInt(mapped))?;
    c.bytes(24)?;
    skip_lp_vec3(c)?;
    c.bytes(3)?;
    if kind == registry::entity_type::FALLING_BLOCK {
        c.map_var_int(&down.block_state)?;
    }
    Ok((entity, kind))
}

fn merchant_offers(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    c.var_int()?;
    let offers = c.var_int()?;
    for _ in 0..offers {
        cost_down(down, c, degraded)?;
        stack_down(down, c, degraded)?;
        if c.array::<1>()? != [0] {
            cost_down(down, c, degraded)?;
        }
        c.bytes(MERCHANT_OFFER_TAIL)?;
    }
    Ok(())
}

fn recipes(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let sets = c.var_int()?;
    for _ in 0..sets {
        c.string()?;
        let items = c.var_int()?;
        for _ in 0..items {
            c.map_var_int(&down.item)?;
        }
    }
    let recipes = c.var_int()?;
    for _ in 0..recipes {
        c.holder_set(&down.item)?;
        slot_display(down, c, degraded, MAX_NESTING)?;
    }
    Ok(())
}

fn recipe_book_add(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let entries = c.var_int()?;
    for _ in 0..entries {
        c.var_int()?;
        recipe_display(down, c, degraded)?;
        c.var_int()?;
        c.var_int()?;
        if c.array::<1>()? != [0] {
            let ingredients = c.var_int()?;
            for _ in 0..ingredients {
                c.holder_set(&down.item)?;
            }
        }
        c.bytes(1)?;
    }
    Ok(())
}

fn recipe_display(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let kind = u16::try_from(c.var_int()?)
        .ok()
        .and_then(RecipeDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    let slots = match kind {
        RecipeDisplayType::CraftingShapeless => c.var_int()?.saturating_add(2),
        RecipeDisplayType::CraftingShaped => {
            c.var_int()?;
            c.var_int()?;
            c.var_int()?.saturating_add(2)
        }
        RecipeDisplayType::Furnace => 4,
        RecipeDisplayType::Stonecutter => 3,
        RecipeDisplayType::Smithing => 5,
    };
    for _ in 0..slots {
        slot_display(down, c, degraded, MAX_NESTING)?;
    }
    if kind == RecipeDisplayType::Furnace {
        c.var_int()?;
        c.bytes(4)?;
    }
    Ok(())
}

fn slot_display(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let at = c.at();
    let raw = c.var_int()?;
    let kind = u16::try_from(raw)
        .ok()
        .and_then(SlotDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    if kind == SlotDisplayType::OnlyWithComponent {
        c.cut(at)?;
        let start = c.mark();
        slot_display(down, c, degraded, depth)?;
        let at = c.at();
        let component = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
        c.cut(at)?;
        let Some(mapped) = down.data_component_type.get(component) else {
            *degraded = degraded.saturating_add(1);
            return Ok(());
        };
        let from = c.mark();
        c.put_encoded(&VarInt(raw))?;
        c.insert(start, from)?;
        return c.put_encoded(&VarInt(
            i32::try_from(mapped).map_err(|_| TranslateError::Internal)?,
        ));
    }
    let nested = match kind {
        SlotDisplayType::Empty | SlotDisplayType::AnyFuel => 0,
        SlotDisplayType::WithAnyPotion | SlotDisplayType::OnlyWithComponent => 1,
        SlotDisplayType::Item => return c.map_var_int(&down.item).map(drop),
        SlotDisplayType::ItemStack => return template_down(down, c, degraded),
        SlotDisplayType::Tag => return c.holder_set(&down.item),
        SlotDisplayType::Dyed | SlotDisplayType::SmithingTrim | SlotDisplayType::WithRemainder => 2,
        SlotDisplayType::Composite => c.var_int()?,
    };
    for _ in 0..nested {
        slot_display(down, c, degraded, depth)?;
    }
    match kind {
        SlotDisplayType::SmithingTrim => c.trim_pattern_holder(),
        _ => Ok(()),
    }
}

fn advancements(
    down: &Remaps,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    c.bytes(1)?;
    let added = c.var_int()?;
    for _ in 0..added {
        c.string()?;
        if c.array::<1>()? != [0] {
            c.string()?;
        }
        if c.array::<1>()? != [0] {
            *degraded = degraded.saturating_add(HOVERS.text(c)?);
            *degraded = degraded.saturating_add(HOVERS.text(c)?);
            template_down(down, c, degraded)?;
            c.var_int()?;
            let flags = i32::from_be_bytes(c.array()?);
            if flags & ADVANCEMENT_BACKGROUND != 0 {
                c.string()?;
            }
        }
        let requirements = c.var_int()?;
        for _ in 0..requirements {
            let alternatives = c.var_int()?;
            for _ in 0..alternatives {
                c.string()?;
            }
        }
        c.bytes(ADVANCEMENT_TAIL)?;
    }
    Ok(())
}

fn track_entity(
    session: &mut SessionState,
    (entity, kind): (i32, u32),
) -> Result<(), TranslateError> {
    if session.entities.contains_key(&entity) || session.entities.len() < session.entity_cap {
        session.entities.insert(entity, kind);
    } else {
        session.counters.entity_cap_reached = session.counters.entity_cap_reached.saturating_add(1);
    }
    Ok(())
}

fn entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = read_var_int(&mut input)?;
    let kind = if session.player == Some(entity) {
        Some(registry::entity_type::PLAYER)
    } else {
        session.entities.get(&entity).copied()
    };
    let zombie = ZOMBIE_FAMILY.iter().any(|family| kind == Some(*family));
    let removed = &mut session.scratch;
    let start = out.buf.len();
    let mut dropped = false;
    let mut degraded = 0u64;
    out.rewrite(target::SET_ENTITY_DATA, body, |c| {
        c.var_int()?;
        let mut untyped_index = false;
        let mut kept = 0usize;
        let mut seen = 0usize;
        loop {
            let at = c.at();
            let [index] = c.array()?;
            if index == ENTITY_DATA_END {
                break;
            }
            seen = seen.saturating_add(1);
            untyped_index |= kind.is_none() && index >= FROSTBITE_CONVERSION_INDEX;
            if zombie && index == FROSTBITE_CONVERSION_INDEX {
                let mut probe = c.rest();
                read_var_int(&mut probe)?;
                if probe.first().is_some_and(|value| *value != 0) {
                    degraded = degraded.saturating_add(1);
                }
                removed.clear();
                let mut value = Cursor::new(c.rest(), removed);
                entity_value(hop, &mut value, &mut 0)?;
                let rest = value.rest();
                c.seek(rest)?;
                c.cut(at)?;
                continue;
            }
            kept = kept.saturating_add(1);
            if zombie && index > FROSTBITE_CONVERSION_INDEX {
                c.cut(at)?;
                c.put(&[index - 1])?;
            }
            entity_value(hop, c, &mut degraded)?;
        }
        dropped = untyped_index || (seen > 0 && kept == 0);
        Ok(())
    })?;
    if dropped {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(degraded);
    }
    Ok(true)
}

fn entity_value(
    hop: &HopContext,
    c: &mut Cursor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let down = &hop.down;
    let serializer = c.var_int()?;
    let value = usize::try_from(serializer)
        .ok()
        .and_then(|index| ENTITY_DATA_SERIALIZERS.get(index))
        .ok_or(MALFORMED)?;
    match *value {
        Value::Fixed(len) => {
            c.bytes(len)?;
        }
        Value::OptionalFixed(len) => {
            if c.array::<1>()? != [0] {
                c.bytes(len)?;
            }
        }
        Value::VarInt => {
            c.var_int()?;
        }
        Value::VarInts(count) => {
            for _ in 0..count {
                c.var_int()?;
            }
        }
        Value::VarLong => {
            let mut rest = c.rest();
            VarLong::decode(&mut rest).map_err(|_| MALFORMED)?;
            c.seek(rest)?;
        }
        Value::String => {
            c.string()?;
        }
        Value::Text => *degraded = degraded.saturating_add(HOVERS.text(c)?),
        Value::OptionalText => *degraded = degraded.saturating_add(HOVERS.optional_text(c)?),
        Value::Stack => stack_down(down, c, degraded)?,
        Value::BlockState => {
            c.map_var_int(&down.block_state)?;
        }
        Value::OptionalBlockState => {
            let at = c.at();
            let state = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
            let mapped = if state == 0 {
                0
            } else {
                down.block_state.wire(state)?
            };
            c.cut(at)?;
            c.put_encoded(&VarInt(mapped))?;
        }
        Value::Particle => particle(down, c, degraded)?,
        Value::Particles => {
            let count = c.var_int()?;
            for _ in 0..count {
                particle(down, c, degraded)?;
            }
        }
        Value::OptionalGlobalPos => {
            if c.array::<1>()? != [0] {
                c.string()?;
                c.bytes(8)?;
            }
        }
        Value::Profile => {
            let profile = ComponentType(registry::data_component_type::PROFILE);
            let mut rest = c.rest();
            SHAPES.check(profile, &mut rest, 0).map_err(|_| MALFORMED)?;
            c.seek(rest)?;
        }
    }
    Ok(())
}
