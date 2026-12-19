use mcrs_minecraft_protocol::VarInt;

use crate::data::registry_ids::v778 as registry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol::nbt::WireNbt;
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
    Editor, Edits, FilterMask, HopContext, Part, Records, SessionState, TextPacket, sound_holder,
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
    rule: impl FnOnce(&mut Editor<'_, '_>, &mut u64) -> Result<(), TranslateError>,
) -> Result<bool, TranslateError> {
    let degraded = &mut session.counters.degraded;
    out.edit(&mut session.edits, target, body, |e| rule(e, degraded))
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
        source::RESPAWN => {
            let seed = session.hashed_seed.unwrap_or(0);
            out.edit(&mut session.edits, target::RESPAWN, body, |e| {
                spawn_info(seed, e)
            })
            .map(|()| true)
        }
        source::ENTITY_POSITION_SYNC => position_sync(&mut session.edits, body, out),
        source::MOVE_ENTITY_POS => {
            relative_move(&mut session.edits, target::MOVE_ENTITY_POS, body, out)
        }
        source::MOVE_ENTITY_POS_ROT => {
            relative_move(&mut session.edits, target::MOVE_ENTITY_POS_ROT, body, out)
        }
        source::EXPLODE => lossy(session, out, target::EXPLODE, body, |c, lost| {
            explosion(&down, c, lost)
        }),
        source::TRANSFER => transfer(session, target::TRANSFER, body, out),
        source::UPDATE_MOB_EFFECT => {
            mob_effect(session, &down, target::UPDATE_MOB_EFFECT, body, out)
        }
        source::REMOVE_MOB_EFFECT => {
            mob_effect(session, &down, target::REMOVE_MOB_EFFECT, body, out)
        }
        source::SOUND => out
            .edit(&mut session.edits, target::SOUND, body, |e| sound(&down, e))
            .map(|()| true),
        source::SOUND_ENTITY => out
            .edit(&mut session.edits, target::SOUND_ENTITY, body, |e| {
                sound(&down, e)
            })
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
            |e, lost| {
                e.read::<VarInt>()?;
                stack_down(&down, e, lost)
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
            lossy(session, out, target::PLACE_GHOST_RECIPE, body, |e, lost| {
                e.read::<VarInt>()?;
                recipe_display(&down, e, lost)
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
            let Some(degraded) = HOVERS.rewrite(out, &mut session.edits, target, layout, body)?
            else {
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
            out.edit(&mut session.edits, target::ADD_ENTITY, body, |e| {
                spawned = add_entity(&down, e)?;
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
            let count = var_int(&mut input)?;
            for _ in 0..count {
                let entity = var_int(&mut input)?;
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
    out.edit(&mut session.edits, target::LOGIN, body, |e| {
        e.bytes(5)?;
        let dimensions = e.read::<VarInt>()?.value().0;
        for _ in 0..dimensions {
            e.read::<&[u8]>()?;
        }
        for _ in 0..3 {
            e.read::<VarInt>()?;
        }
        e.bytes(3)?;
        spawn_info(seed, e)
    })
    .map(|()| true)
}

fn spawn_info(seed: i64, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    let dimension = e.read::<&[u8]>()?;
    e.insert(&dimension, &seed)?;
    let modes = e.bytes(2)?;
    e.insert(&modes, &0u8)
}

fn position_sync(
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut entity = 0;
    let mut head_yaw = 0.0;
    out.edit(edits, target::ENTITY_POSITION_SYNC, body, |e| {
        entity = e.read::<VarInt>()?.value().0;
        match e.read::<VarInt>()?.value().0 {
            0 => {
                e.bytes(24)?;
            }
            1 => {
                let steps = e.read::<VarInt>()?.value().0;
                for _ in 0..steps {
                    e.bytes(24)?;
                    e.read::<VarInt>()?;
                }
                let on_ground = e.bytes(1)?;
                e.remove(&on_ground)?;
            }
            _ => return Err(MALFORMED),
        }
        e.bytes(8)?;
        let yaw = e.read::<f32>()?;
        head_yaw = *yaw.value();
        e.remove(&yaw)
    })?;
    out.edit(edits, target::ROTATE_HEAD, &[], |e| {
        e.insert(&e.here(), &(VarInt(entity), packed_angle(head_yaw)))
    })?;
    Ok(true)
}

fn packed_angle(degrees: f32) -> u8 {
    (degrees * 256.0 / 360.0).floor() as i32 as u8
}

fn relative_move(
    edits: &mut Edits,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    var_int(&mut input)?;
    let properties = var_int(&mut input)?;
    if (properties as u32 >> 1) as i32 <= 0 {
        return Ok(false);
    }
    out.edit(edits, id, body, |e| {
        e.read::<VarInt>()?;
        e.read::<VarInt>()?;
        let flags = e.bytes(1)?;
        e.remove(&flags)
    })
    .map(|()| true)
}

fn explosion(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let center = e.bytes(32)?;
    e.insert(&center, &0u8)?;
    let particle_flag = e.read::<u8>()?;
    e.remove(&particle_flag)?;
    if *particle_flag.value() != 0 {
        particle(down, e, degraded)?;
    } else {
        empty_particle(down, e, &particle_flag)?;
    }
    let sound_flag = e.read::<u8>()?;
    e.remove(&sound_flag)?;
    let sound_present = *sound_flag.value() != 0;
    if sound_present {
        sound(down, e)?;
    } else {
        e.insert(&sound_flag, &VarInt(INTENTIONALLY_EMPTY_777 + 1))?;
    }
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        particle(down, e, degraded)?;
        e.bytes(8)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    e.insert(&e.here(), &u8::from(sound_present))
}

fn knockback(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = var_int(&mut input)?;
    if session.player != Some(entity) {
        session.count_drop();
        return Ok(true);
    }
    let knockback = lp_vec3(&mut input)?;
    let down = hop.down;
    out.edit(&mut session.edits, target::EXPLODE, &[], |e| {
        let at = e.here();
        e.insert(&at, &(KNOCKBACK_CENTER, 0.0f32, 0i32, 1u8))?;
        e.insert(&at, &knockback)?;
        empty_particle(&down, e, &at)?;
        e.insert(&at, &(VarInt(INTENTIONALLY_EMPTY_777 + 1), VarInt(0), 0u8))
    })?;
    session.count_emulation();
    Ok(true)
}

fn empty_particle<'a, T>(
    down: &Remaps,
    e: &mut Editor<'a, '_>,
    after: &Part<'a, T>,
) -> Result<(), TranslateError> {
    let particle = VarInt(down.particle_type.wire(registry::particle_type::BLOCK)?);
    let air = VarInt(down.block_state.wire(AIR_STATE)?);
    e.insert(after, &(particle, air))
}

fn lp_vec3(input: &mut &[u8]) -> Result<[f64; 3], TranslateError> {
    let low = u64::from(byte(input)?);
    if low == 0 {
        return Ok([0.0; 3]);
    }
    let middle = u64::from(byte(input)?);
    let high = u64::from(u32::decode(input).map_err(|_| MALFORMED)?);
    let packed = high << 16 | middle << 8 | low;
    let mut scale = low & 3;
    if low & 4 != 0 {
        scale |= u64::from(var_int(input)? as u32) << 2;
    }
    let scale = scale as f64;
    Ok([3, 18, 33].map(|shift| {
        let quantized = ((packed >> shift) & 32767) as f64;
        (quantized.min(32766.0) * 2.0 / 32766.0 - 1.0) * scale
    }))
}

fn skip_lp_vec3(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let low = *e.read::<u8>()?.value();
    if low == 0 {
        return Ok(());
    }
    e.bytes(5)?;
    if low & 4 != 0 {
        e.read::<VarInt>()?;
    }
    Ok(())
}

fn mob_effect(
    session: &mut SessionState,
    down: &Remaps,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    out.edit(&mut session.edits, id, body, |e| {
        e.read::<VarInt>()?;
        e.map_var_int(&down.mob_effect).map(drop)
    })
    .map(|()| true)
}

fn sound(down: &Remaps, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let holder = e.read::<VarInt>()?;
    if holder.value().0 == 0 {
        e.read::<&[u8]>()?;
        if *e.read::<u8>()?.value() != 0 {
            e.bytes(4)?;
        }
        return Ok(());
    }
    let id = u32::try_from(holder.value().0.wrapping_sub(1)).map_err(|_| MALFORMED)?;
    e.replace(&holder, &sound_holder(&down.sound_event, id)?)
}

fn particle(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let read = e.read::<VarInt>()?;
    let id = u32::try_from(read.value().0).map_err(|_| MALFORMED)?;
    let target = down.particle_type.wire(id)?;
    if target != read.value().0 {
        e.replace(&read, &VarInt(target))?;
    }
    let kind = u16::try_from(id)
        .ok()
        .and_then(ParticleType::from_protocol_id)
        .ok_or(MALFORMED)?;
    match kind {
        ParticleType::Block
        | ParticleType::BlockMarker
        | ParticleType::FallingDust
        | ParticleType::DustPillar
        | ParticleType::BlockCrumble => e.map_var_int(&down.block_state).map(drop),
        ParticleType::Item => stack_down(down, e, degraded),
        ParticleType::CurrentDown | ParticleType::BubbleColumnUp => {
            let removed = e.bytes(4)?;
            e.remove(&removed)
        }
        ParticleType::Geyser
        | ParticleType::GeyserPlume
        | ParticleType::DragonBreath
        | ParticleType::EntityEffect
        | ParticleType::TintedLeaves
        | ParticleType::Flash
        | ParticleType::SculkCharge => e.bytes(4).map(drop),
        ParticleType::GeyserBase
        | ParticleType::GeyserPoof
        | ParticleType::Dust
        | ParticleType::Effect
        | ParticleType::InstantEffect => e.bytes(8).map(drop),
        ParticleType::DustColorTransition => e.bytes(12).map(drop),
        ParticleType::Shriek => e.read::<VarInt>().map(drop),
        ParticleType::Vibration => {
            match e.read::<VarInt>()?.value().0 {
                0 => {
                    e.bytes(8)?;
                }
                1 => {
                    e.read::<VarInt>()?;
                    e.bytes(4)?;
                }
                _ => return Err(MALFORMED),
            }
            e.read::<VarInt>().map(drop)
        }
        ParticleType::Trail => {
            e.bytes(28)?;
            e.read::<VarInt>().map(drop)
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
    out.edit(&mut session.edits, target::AWARD_STATS, body, |e| {
        let entries = e.read::<VarInt>()?;
        let mut count = 0u32;
        for _ in 0..entries.value().0 {
            let entry = e.span(|e| {
                let stat_type = e.read::<VarInt>()?.value().0;
                let read = e.read::<VarInt>()?;
                let value = u32::try_from(read.value().0).map_err(|_| MALFORMED)?;
                e.read::<VarInt>()?;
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
                    StatType::Killed | StatType::KilledBy => {
                        Some((down.entity_type, up.entity_type))
                    }
                    StatType::Custom => None,
                };
                let mapped = match remaps {
                    None => Some(value),
                    Some((down, up)) => down
                        .get(value)
                        .filter(|target| up.get(*target) == Some(value)),
                };
                if let Some(mapped) = mapped
                    && mapped != value
                {
                    let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
                    e.replace(&read, &VarInt(mapped))?;
                }
                Ok(mapped.is_some())
            })?;
            if *entry.value() {
                count = count.saturating_add(1);
            } else {
                removed = removed.saturating_add(1);
                e.remove(&entry)?;
            }
        }
        if !e.rest().is_empty() {
            return Err(MALFORMED);
        }
        e.recount(&entries, count)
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
    let window = var_int(&mut input)?;
    let menu = u32::try_from(var_int(&mut input)?).map_err(|_| MALFORMED)?;
    let Some(mapped) = hop.down.menu.get(menu) else {
        if !session.jukebox_windows.contains(&window) {
            session.jukebox_windows.push(window);
        }
        session.count_drop();
        return Ok(true);
    };
    session.jukebox_windows.retain(|open| *open != window);
    let mut degraded = 0u64;
    out.edit(&mut session.edits, target::OPEN_SCREEN, body, |e| {
        e.read::<VarInt>()?;
        let menu = e.read::<VarInt>()?;
        let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
        if mapped != menu.value().0 {
            e.replace(&menu, &VarInt(mapped))?;
        }
        degraded = text(e)?;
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
    let window = var_int(&mut &body[..])?;
    if session.jukebox_windows.contains(&window) {
        if let Container::Close = kind {
            session.jukebox_windows.retain(|open| *open != window);
        }
        session.count_drop();
        return Ok(true);
    }
    let down = hop.down;
    let degraded = &mut session.counters.degraded;
    let edits = &mut session.edits;
    match kind {
        Container::Content => out
            .edit(edits, target::CONTAINER_SET_CONTENT, body, |e| {
                e.read::<VarInt>()?;
                e.read::<VarInt>()?;
                let slots = e.read::<VarInt>()?.value().0;
                for _ in 0..slots {
                    stack_down(&down, e, degraded)?;
                }
                stack_down(&down, e, degraded)
            })
            .map(|()| true),
        Container::Slot => out
            .edit(edits, target::CONTAINER_SET_SLOT, body, |e| {
                e.read::<VarInt>()?;
                e.read::<VarInt>()?;
                e.bytes(2)?;
                stack_down(&down, e, degraded)
            })
            .map(|()| true),
        Container::Data | Container::Close => Ok(false),
    }
}

fn equipment(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    loop {
        let slot = *e.read::<u8>()?.value();
        stack_down(down, e, degraded)?;
        if slot & MORE_EQUIPMENT == 0 {
            return Ok(());
        }
    }
}

fn add_entity(down: &Remaps, e: &mut Editor<'_, '_>) -> Result<(i32, u32), TranslateError> {
    let entity = e.read::<VarInt>()?.value().0;
    e.bytes(16)?;
    let read = e.read::<VarInt>()?;
    let kind = u32::try_from(read.value().0).map_err(|_| MALFORMED)?;
    let mapped = down.entity_type.wire(kind)?;
    if mapped != read.value().0 {
        e.replace(&read, &VarInt(mapped))?;
    }
    e.bytes(24)?;
    skip_lp_vec3(e)?;
    e.bytes(3)?;
    if kind == registry::entity_type::FALLING_BLOCK {
        e.map_var_int(&down.block_state)?;
    }
    Ok((entity, kind))
}

fn merchant_offers(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    e.read::<VarInt>()?;
    let offers = e.read::<VarInt>()?.value().0;
    for _ in 0..offers {
        cost_down(down, e, degraded)?;
        stack_down(down, e, degraded)?;
        if *e.read::<u8>()?.value() != 0 {
            cost_down(down, e, degraded)?;
        }
        e.bytes(MERCHANT_OFFER_TAIL)?;
    }
    Ok(())
}

fn recipes(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let sets = e.read::<VarInt>()?.value().0;
    for _ in 0..sets {
        e.read::<&[u8]>()?;
        let items = e.read::<VarInt>()?.value().0;
        for _ in 0..items {
            e.map_var_int(&down.item)?;
        }
    }
    let recipes = e.read::<VarInt>()?.value().0;
    for _ in 0..recipes {
        e.holder_set(&down.item)?;
        slot_display(down, e, degraded, MAX_NESTING)?;
    }
    Ok(())
}

fn recipe_book_add(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let entries = e.read::<VarInt>()?.value().0;
    for _ in 0..entries {
        e.read::<VarInt>()?;
        recipe_display(down, e, degraded)?;
        e.read::<VarInt>()?;
        e.read::<VarInt>()?;
        if *e.read::<u8>()?.value() != 0 {
            let ingredients = e.read::<VarInt>()?.value().0;
            for _ in 0..ingredients {
                e.holder_set(&down.item)?;
            }
        }
        e.bytes(1)?;
    }
    Ok(())
}

fn recipe_display(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let kind = u16::try_from(e.read::<VarInt>()?.value().0)
        .ok()
        .and_then(RecipeDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    let slots = match kind {
        RecipeDisplayType::CraftingShapeless => e.read::<VarInt>()?.value().0.saturating_add(2),
        RecipeDisplayType::CraftingShaped => {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            e.read::<VarInt>()?.value().0.saturating_add(2)
        }
        RecipeDisplayType::Furnace => 4,
        RecipeDisplayType::Stonecutter => 3,
        RecipeDisplayType::Smithing => 5,
    };
    for _ in 0..slots {
        slot_display(down, e, degraded, MAX_NESTING)?;
    }
    if kind == RecipeDisplayType::Furnace {
        e.read::<VarInt>()?;
        e.bytes(4)?;
    }
    Ok(())
}

fn slot_display(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
    depth: u32,
) -> Result<(), TranslateError> {
    let depth = depth
        .checked_sub(1)
        .ok_or(TranslateError::Budget(BudgetKind::Nesting))?;
    let display = e.read::<VarInt>()?;
    let kind = u16::try_from(display.value().0)
        .ok()
        .and_then(SlotDisplayType::from_protocol_id)
        .ok_or(MALFORMED)?;
    if kind == SlotDisplayType::OnlyWithComponent {
        slot_display(down, e, degraded, depth)?;
        let read = e.read::<VarInt>()?;
        let component = u32::try_from(read.value().0).map_err(|_| MALFORMED)?;
        let Some(mapped) = down.data_component_type.get(component) else {
            *degraded = degraded.saturating_add(1);
            e.remove(&display)?;
            return e.remove(&read);
        };
        let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
        if mapped != read.value().0 {
            e.replace(&read, &VarInt(mapped))?;
        }
        return Ok(());
    }
    let nested = match kind {
        SlotDisplayType::Empty | SlotDisplayType::AnyFuel => 0,
        SlotDisplayType::WithAnyPotion | SlotDisplayType::OnlyWithComponent => 1,
        SlotDisplayType::Item => return e.map_var_int(&down.item).map(drop),
        SlotDisplayType::ItemStack => return template_down(down, e, degraded),
        SlotDisplayType::Tag => return e.holder_set(&down.item),
        SlotDisplayType::Dyed | SlotDisplayType::SmithingTrim | SlotDisplayType::WithRemainder => 2,
        SlotDisplayType::Composite => e.read::<VarInt>()?.value().0,
    };
    for _ in 0..nested {
        slot_display(down, e, degraded, depth)?;
    }
    match kind {
        SlotDisplayType::SmithingTrim => e.trim_pattern_holder(),
        _ => Ok(()),
    }
}

fn advancements(
    down: &Remaps,
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    e.bytes(1)?;
    let added = e.read::<VarInt>()?.value().0;
    for _ in 0..added {
        e.read::<&[u8]>()?;
        if *e.read::<u8>()?.value() != 0 {
            e.read::<&[u8]>()?;
        }
        if *e.read::<u8>()?.value() != 0 {
            *degraded = degraded.saturating_add(text(e)?);
            *degraded = degraded.saturating_add(text(e)?);
            template_down(down, e, degraded)?;
            e.read::<VarInt>()?;
            let flags = *e.read::<i32>()?.value();
            if flags & ADVANCEMENT_BACKGROUND != 0 {
                e.read::<&[u8]>()?;
            }
        }
        let requirements = e.read::<VarInt>()?.value().0;
        for _ in 0..requirements {
            let alternatives = e.read::<VarInt>()?.value().0;
            for _ in 0..alternatives {
                e.read::<&[u8]>()?;
            }
        }
        e.bytes(ADVANCEMENT_TAIL)?;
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
    let entity = var_int(&mut input)?;
    let kind = if session.player == Some(entity) {
        Some(registry::entity_type::PLAYER)
    } else {
        session.entities.get(&entity).copied()
    };
    let zombie = ZOMBIE_FAMILY.iter().any(|family| kind == Some(*family));
    let start = out.buf.len();
    let mut dropped = false;
    let mut degraded = 0u64;
    out.edit(&mut session.edits, target::SET_ENTITY_DATA, body, |e| {
        e.read::<VarInt>()?;
        let mut untyped_index = false;
        let mut kept = 0usize;
        let mut seen = 0usize;
        loop {
            let index = *e.rest().first().ok_or(MALFORMED)?;
            if index == ENTITY_DATA_END {
                e.bytes(1)?;
                break;
            }
            seen = seen.saturating_add(1);
            untyped_index |= kind.is_none() && index >= FROSTBITE_CONVERSION_INDEX;
            if zombie && index == FROSTBITE_CONVERSION_INDEX {
                let mut probe = e.rest().get(1..).unwrap_or_default();
                var_int(&mut probe)?;
                if probe.first().is_some_and(|value| *value != 0) {
                    degraded = degraded.saturating_add(1);
                }
                let entry = e.span(|e| {
                    e.bytes(1)?;
                    entity_value(hop, e, &mut 0)
                })?;
                e.remove(&entry)?;
                continue;
            }
            kept = kept.saturating_add(1);
            let read = e.bytes(1)?;
            if zombie && index > FROSTBITE_CONVERSION_INDEX {
                e.replace(&read, &(index - 1))?;
            }
            entity_value(hop, e, &mut degraded)?;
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
    e: &mut Editor<'_, '_>,
    degraded: &mut u64,
) -> Result<(), TranslateError> {
    let down = &hop.down;
    let serializer = e.read::<VarInt>()?.value().0;
    let value = usize::try_from(serializer)
        .ok()
        .and_then(|index| ENTITY_DATA_SERIALIZERS.get(index))
        .ok_or(MALFORMED)?;
    match *value {
        Value::Fixed(len) => {
            e.bytes(len)?;
        }
        Value::OptionalFixed(len) => {
            if *e.read::<u8>()?.value() != 0 {
                e.bytes(len)?;
            }
        }
        Value::VarInt => {
            e.read::<VarInt>()?;
        }
        Value::VarInts(count) => {
            for _ in 0..count {
                e.read::<VarInt>()?;
            }
        }
        Value::VarLong => {
            e.read::<VarLong>()?;
        }
        Value::String => {
            e.read::<&[u8]>()?;
        }
        Value::Text => *degraded = degraded.saturating_add(text(e)?),
        Value::OptionalText => {
            *degraded = degraded.saturating_add(HOVERS.optional_text(e)?);
        }
        Value::Stack => stack_down(down, e, degraded)?,
        Value::BlockState => {
            e.map_var_int(&down.block_state)?;
        }
        Value::OptionalBlockState => {
            let read = e.read::<VarInt>()?;
            let state = u32::try_from(read.value().0).map_err(|_| MALFORMED)?;
            let mapped = if state == 0 {
                0
            } else {
                down.block_state.wire(state)?
            };
            if mapped != read.value().0 {
                e.replace(&read, &VarInt(mapped))?;
            }
        }
        Value::Particle => particle(down, e, degraded)?,
        Value::Particles => {
            let count = e.read::<VarInt>()?.value().0;
            for _ in 0..count {
                particle(down, e, degraded)?;
            }
        }
        Value::OptionalGlobalPos => {
            if *e.read::<u8>()?.value() != 0 {
                e.read::<&[u8]>()?;
                e.bytes(8)?;
            }
        }
        Value::Profile => {
            let profile = ComponentType(registry::data_component_type::PROFILE);
            let mut rest = e.rest();
            SHAPES.check(profile, &mut rest, 0).map_err(|_| MALFORMED)?;
            e.read_to(rest)?;
        }
    }
    Ok(())
}

fn text(e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    let text = e.read::<WireNbt>()?;
    HOVERS.text(e, &text)
}

fn byte(input: &mut &[u8]) -> Result<u8, TranslateError> {
    u8::decode(input).map_err(|_| MALFORMED)
}

fn var_int(input: &mut &[u8]) -> Result<i32, TranslateError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| MALFORMED)
}
