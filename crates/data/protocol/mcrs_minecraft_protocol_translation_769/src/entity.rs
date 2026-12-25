use alloc::collections::BTreeMap;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::wire::decode_whole;
use mcrs_minecraft_protocol::{Decode, RawBytes, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundTeleportEntity, MinecartStep};
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as target_ids;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_field::{ByteAngle, EntityDataKind, LpVec3, position_delta};
use mcrs_minecraft_protocol_layout::registry_ids::v769::{cat_variant, frog_variant};
use mcrs_minecraft_protocol_translation_core::{
    CLOCK_TICKS, Editor, EntityHead, Frame, HopContext, MALFORMED, Part, TranslateError,
    removed_entities,
};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, DataEnd, DataEntry, DataPacket, Handled, Stacks, Walks, entity_ref, filter_entity_data,
    insert_packet, map_added_entity, map_entity_value, map_particle,
};

use crate::configuration::{CAT_VARIANT, FROG_VARIANT};
use crate::saved::HOVERS;
use crate::stack::RULES;
use crate::state::{HeldOrb, Mount, Repeat, State};

const PIG_SADDLE_INDEX: u8 = 17;
const STRIDER_SADDLE_INDEX: u8 = 19;
const HORSE_FLAGS_INDEX: u8 = 17;
const SADDLED_BIT: u8 = 0x04;
const ORB_VALUE_INDEX: u8 = 8;
const CART_BLOCK_INDEX: u8 = 11;
const CART_OFFSET_INDEX: u8 = 12;
const CART_SHOWN_INDEX: u8 = 13;
const CHEST_OFFSET: i32 = 8;
const HOPPER_OFFSET: i32 = 1;
const CART_OFFSET: i32 = 6;
const DEFAULT_CAT: &str = "minecraft:black";
const DEFAULT_FROG: &str = "minecraft:temperate";
const SADDLE_SLOT: u8 = 7;
const MORE_EQUIPMENT: u8 = 0x80;
const DEFAULT_ORB_VALUE: i16 = 1;
const MOOSHROOMS: [&str; 2] = ["red", "brown"];
const FAR_BLOCKS: f64 = 8.0;
const REPEAT_CLOCKS: u8 = 3;

const _: () = assert!(
    (REPEAT_CLOCKS - 1) * CLOCK_TICKS >= 5 && REPEAT_CLOCKS * CLOCK_TICKS <= 20,
    "a repeat comes 5 to 20 ticks after a far move"
);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Saddle {
    Boolean { index: u8 },
    HorseFlag,
}

const SADDLE_MOBS: [(EntityType, Saddle); 8] = [
    (
        EntityType::Pig,
        Saddle::Boolean {
            index: PIG_SADDLE_INDEX,
        },
    ),
    (
        EntityType::Strider,
        Saddle::Boolean {
            index: STRIDER_SADDLE_INDEX,
        },
    ),
    (EntityType::Horse, Saddle::HorseFlag),
    (EntityType::Donkey, Saddle::HorseFlag),
    (EntityType::Mule, Saddle::HorseFlag),
    (EntityType::SkeletonHorse, Saddle::HorseFlag),
    (EntityType::ZombieHorse, Saddle::HorseFlag),
    (EntityType::Camel, Saddle::HorseFlag),
];

pub(crate) fn saddle_of(mob: impl Fn(EntityType) -> bool) -> Option<Saddle> {
    let row = SADDLE_MOBS.iter().find(|(kind, _)| mob(*kind));
    row.map(|(_, saddle)| *saddle)
}

fn is_horse(kind: EntityType) -> bool {
    saddle_of(|mob| mob == kind) == Some(Saddle::HorseFlag)
}

fn is_minecart(kind: EntityType) -> bool {
    matches!(
        kind,
        EntityType::Minecart
            | EntityType::ChestMinecart
            | EntityType::FurnaceMinecart
            | EntityType::TntMinecart
            | EntityType::HopperMinecart
            | EntityType::SpawnerMinecart
            | EntityType::CommandBlockMinecart
    )
}

fn removed(kind: EntityType, index: u8) -> bool {
    matches!(
        (kind, index),
        (EntityType::Pig, 18)
            | (EntityType::Cow | EntityType::Chicken, 17)
            | (EntityType::Wolf, 23)
    )
}

fn shifted(kind: EntityType, index: u8) -> u8 {
    match (kind, index) {
        (EntityType::Pig, 17) | (EntityType::Dolphin | EntityType::Turtle, 17 | 18) => {
            index.saturating_add(1)
        }
        _ if is_minecart(kind) && index >= CART_SHOWN_INDEX => index.saturating_add(1),
        _ => index,
    }
}

struct Row<'r, 'a> {
    hop: &'r HopContext,
    entity: i32,
    kind: EntityType,
    index: u8,
    serializer: Part<'a, VarInt>,
}

pub(crate) fn entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let found = entity_ref(c.hop, c.session, frame.body)?;
    let orb_held = c.state.orb.is_some_and(|orb| orb.entity == found.entity);
    if !orb_held {
        release_orb(c, None)?;
    }
    let kind = if orb_held {
        Some(EntityType::ExperienceOrb)
    } else {
        found.kind
    };
    let hop = c.hop;
    let packet = DataPacket {
        target: c.target()?,
        body: frame.body,
        untyped_from: kind.is_none().then_some(ORB_VALUE_INDEX),
    };
    let start = c.out.buf.len();
    let mut lost = 0;
    let mut orb_value = None;
    let state = &mut *c.state;
    let end = filter_entity_data(
        hop,
        c.session,
        &mut c.out,
        packet,
        |stacks, e, index| {
            let at = *index.value();
            let field = e.read::<VarInt>()?;
            let serializer = field.value().0;
            let from = hop.down.from.entity_data;
            let Some(kind) = kind else {
                map_value(stacks, e, serializer)?;
                return Ok(DataEntry::Kept);
            };
            if kind == EntityType::ExperienceOrb && at == ORB_VALUE_INDEX {
                let read = e.read::<VarInt>()?.value().0;
                if orb_held {
                    orb_value = Some(read);
                } else {
                    lost += 1;
                }
                return Ok(DataEntry::Removed);
            }
            if removed(kind, at) || from.convert(serializer, &hop.down.to.entity_data).is_none() {
                map_value(stacks, e, serializer)?;
                lost += 1;
                return Ok(DataEntry::Removed);
            }
            let row = Row {
                hop,
                entity: found.entity,
                kind,
                index: at,
                serializer: field,
            };
            if is_minecart(kind) && matches!(at, CART_BLOCK_INDEX | CART_OFFSET_INDEX) {
                cart_value(stacks, e, index, &row, &mut state.carts)?;
                return Ok(DataEntry::Kept);
            }
            let index_now = shifted(kind, at);
            if index_now != at {
                e.replace(index, &index_now)?;
            }
            row_value(stacks, e, &row, &mut state.mounts)?;
            Ok(DataEntry::Kept)
        },
        |_, _| {},
    )?;
    c.session.count_degraded(lost);
    if orb_held {
        release_orb_before(c, start, orb_value)?;
    } else if end == DataEnd::Dropped {
        if kind.is_none() {
            c.session.count_drop();
        } else {
            let data = c.target()?;
            insert_packet(c, data, &(VarInt(found.entity), METADATA_END))?;
        }
    }
    Ok(Handled::Done)
}

fn release_orb_before(
    c: &mut Ctx<'_, State>,
    start: usize,
    value: Option<i32>,
) -> Result<(), TranslateError> {
    let data_end = c.out.buf.len();
    release_orb(c, value)?;
    if let Some(written) = c.out.buf.get_mut(start..) {
        let orb_len = written.len().saturating_sub(data_end - start);
        written.rotate_right(orb_len);
    }
    Ok(())
}

fn row_value<'a>(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'a, '_>,
    row: &Row<'_, 'a>,
    mounts: &mut BTreeMap<i32, Mount>,
) -> Result<(), TranslateError> {
    let serializer = row.serializer.value().0;
    let value = row.hop.down.from.entity_data.kind(serializer);
    match (row.kind, row.index, value) {
        (EntityType::Mooshroom, 17, Some(EntityDataKind::VarInt)) => {
            return mooshroom(e, row);
        }
        (EntityType::Cat, 19, Some(EntityDataKind::CatVariant)) => {
            let keys = &cat_variant::KEYS;
            variant(stacks, e, CAT_VARIANT, keys, DEFAULT_CAT)?;
        }
        (EntityType::Frog, 17, Some(EntityDataKind::FrogVariant)) => {
            let keys = &frog_variant::KEYS;
            variant(stacks, e, FROG_VARIANT, keys, DEFAULT_FROG)?;
        }
        (EntityType::Wolf, 22, Some(EntityDataKind::WolfVariant)) => {
            let id = e.read::<VarInt>()?;
            let holder = id.value().0.checked_add(1).ok_or(MALFORMED)?;
            e.replace(&id, &VarInt(holder))?;
        }
        (_, HORSE_FLAGS_INDEX, Some(EntityDataKind::Byte)) if is_horse(row.kind) => {
            return horse_flags(e, mounts.entry(row.entity).or_default());
        }
        _ => map_value(stacks, e, serializer)?,
    }
    convert(e, row.hop, &row.serializer)
}

fn mooshroom<'a>(e: &mut Editor<'a, '_>, row: &Row<'_, 'a>) -> Result<(), TranslateError> {
    let variant = e.read::<VarInt>()?;
    let name = usize::try_from(variant.value().0)
        .ok()
        .and_then(|id| MOOSHROOMS.get(id))
        .ok_or(MALFORMED)?;
    e.replace(
        &row.serializer,
        &serializer(row.hop, EntityDataKind::String)?,
    )?;
    e.replace(&variant, name)
}

fn horse_flags(e: &mut Editor<'_, '_>, held: &mut Mount) -> Result<(), TranslateError> {
    let flags = e.read::<u8>()?;
    held.flags = *flags.value();
    let shown = if held.saddled {
        held.flags | SADDLED_BIT
    } else {
        held.flags & !SADDLED_BIT
    };
    if shown != held.flags {
        e.replace(&flags, &shown)?;
    }
    Ok(())
}

fn cart_value<'a>(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'a, '_>,
    index: &Part<'a, u8>,
    row: &Row<'_, 'a>,
    carts: &mut BTreeMap<i32, i32>,
) -> Result<(), TranslateError> {
    if row.index == CART_OFFSET_INDEX {
        let offset = e.read::<VarInt>()?.value().0;
        carts.insert(row.entity, offset);
        return Ok(());
    }
    let offset = carts.get(&row.entity).copied();
    let offset = offset.unwrap_or(cart_offset(row.kind));
    cart_block(stacks, e, index, row, offset)
}

fn cart_offset(kind: EntityType) -> i32 {
    match kind {
        EntityType::ChestMinecart => CHEST_OFFSET,
        EntityType::HopperMinecart => HOPPER_OFFSET,
        _ => CART_OFFSET,
    }
}

fn cart_block<'a>(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'a, '_>,
    index: &Part<'a, u8>,
    row: &Row<'_, 'a>,
    offset: i32,
) -> Result<(), TranslateError> {
    let boolean = serializer(row.hop, EntityDataKind::Boolean)?;
    let var_int = serializer(row.hop, EntityDataKind::VarInt)?;
    let block = e.read::<VarInt>()?;
    let id = u32::try_from(block.value().0).map_err(|_| MALFORMED)?;
    if id == 0 {
        e.replace(index, &CART_SHOWN_INDEX)?;
        e.replace(&row.serializer, &boolean)?;
        return e.replace(&block, &false);
    }
    e.replace(&row.serializer, &var_int)?;
    let states = stacks.remaps().block_state;
    e.replace_var_int(&block, states.wire(id)?)?;
    let shown = (CART_SHOWN_INDEX, boolean, true);
    if e.rest().first() == Some(&CART_OFFSET_INDEX) {
        e.insert(&block, &shown)
    } else {
        let offset = (CART_OFFSET_INDEX, var_int, VarInt(offset));
        e.insert(&block, &(offset, shown))
    }
}

fn variant(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    registry: &str,
    older: &[&str],
    default: &str,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let mut input = field.bytes();
    let id = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let id = u32::try_from(id).map_err(|_| MALFORMED)?;
    let key = stacks.holder_key(registry, id);
    let place = |key: &str| older.iter().position(|known| *known == key);
    let mapped = if let Some(known) = key.and_then(place) {
        known
    } else {
        stacks.count(1);
        place(default).ok_or(TranslateError::Internal)?
    };
    let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
    e.replace(&field, &VarInt(mapped))
}

fn serializer(hop: &HopContext, kind: EntityDataKind) -> Result<VarInt, TranslateError> {
    let id = hop.down.to.entity_data.id(kind);
    id.map(VarInt).ok_or(TranslateError::Internal)
}

fn convert<'a>(
    e: &mut Editor<'a, '_>,
    hop: &HopContext,
    field: &Part<'a, VarInt>,
) -> Result<(), TranslateError> {
    let source = field.value().0;
    let older = hop
        .down
        .from
        .entity_data
        .convert(source, &hop.down.to.entity_data)
        .ok_or(TranslateError::Internal)?;
    if older != source {
        e.replace(field, &VarInt(older))?;
    }
    Ok(())
}

fn map_value(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    serializer: i32,
) -> Result<(), TranslateError> {
    let lost = map_entity_value(
        stacks,
        e,
        serializer,
        &HOVERS,
        Walks {
            stack: |stacks, e| RULES.down(stacks, e),
            particle: |stacks, e| map_particle(stacks, e, |s, e| RULES.down(s, e)),
        },
    )?;
    stacks.count(lost);
    Ok(())
}

#[derive(Default)]
struct Seen {
    saddle: Option<bool>,
    kept: usize,
}

pub(crate) fn set_equipment(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    release_orb(c, None)?;
    let found = entity_ref(c.hop, c.session, frame.body)?;
    let mount = found.kind.and_then(|kind| saddle_of(|mob| mob == kind));
    let target = c.target()?;
    let hop = c.hop;
    let start = c.out.buf.len();
    let mut seen = Seen::default();
    let mut degraded = 0u64;
    let session = &mut *c.session;
    let holders = &session.registries.writer.get().holder_ids;
    c.out.edit(target, frame.body, |e| {
        e.read::<VarInt>()?;
        let mut last_kept = None;
        loop {
            let mut more = false;
            let mut lost = 0;
            let entry = e.span(|e| {
                let slot_field = e.read::<u8>()?;
                let slot = *slot_field.value();
                more = slot & MORE_EQUIPMENT != 0;
                let filled = e.rest().first().is_some_and(|count| *count != 0);
                RULES.down(&mut Stacks::new(&hop.down, holders, &mut lost), e)?;
                Ok((slot_field, slot & !MORE_EQUIPMENT, filled))
            })?;
            let (slot_field, slot, filled) = entry.value();
            if *slot == SADDLE_SLOT {
                seen.saddle = Some(*filled);
                e.remove(&entry)?;
                if !more && let Some((field, slot)) = last_kept {
                    e.replace(&field, &slot)?;
                }
            } else {
                degraded = lost.saturating_add(degraded);
                seen.kept = seen.kept.saturating_add(1);
                last_kept = Some((*slot_field, *slot));
            }
            if !more {
                return Ok(());
            }
        }
    })?;
    if seen.saddle.is_some() && seen.kept == 0 {
        c.out.buf.truncate(start);
    }
    c.session.count_degraded(degraded);
    let Some(saddled) = seen.saddle else {
        return Ok(Handled::Done);
    };
    let Some(saddle) = mount else {
        if seen.kept == 0 {
            c.session.count_drop();
        } else {
            c.session.count_degraded(1);
        }
        return Ok(Handled::Done);
    };
    let held = c.state.mounts.entry(found.entity).or_default();
    held.saddled = saddled;
    let (index, kind, value) = match saddle {
        Saddle::Boolean { index } => (index, EntityDataKind::Boolean, u8::from(saddled)),
        Saddle::HorseFlag => (
            HORSE_FLAGS_INDEX,
            EntityDataKind::Byte,
            if saddled {
                held.flags | SADDLED_BIT
            } else {
                held.flags & !SADDLED_BIT
            },
        ),
    };
    c.session.count_emulation();
    insert_packet(
        c,
        target_ids::SET_ENTITY_DATA,
        &(
            (VarInt(found.entity), index),
            serializer(hop, kind)?,
            value,
            METADATA_END,
        ),
    )?;
    Ok(Handled::Done)
}

fn release_orb(c: &mut Ctx<'_, State>, value: Option<i32>) -> Result<(), TranslateError> {
    let Some(orb) = c.state.orb.take() else {
        return Ok(());
    };
    let value = value.map_or(DEFAULT_ORB_VALUE, |value| {
        i16::try_from(value.clamp(i32::from(DEFAULT_ORB_VALUE), i32::from(i16::MAX)))
            .unwrap_or(DEFAULT_ORB_VALUE)
    });
    c.session.count_emulation();
    insert_packet(
        c,
        target_ids::ADD_EXPERIENCE_ORB,
        &(VarInt(orb.entity), RawBytes(&orb.position), value),
    )
}

pub(crate) fn add_entity(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    release_orb(c, None)?;
    let EntityHead { entity, kind, rest } = EntityHead::read(frame.body)?;
    let types = c
        .hop
        .down
        .from
        .entity_types
        .ok_or(TranslateError::Internal)?;
    c.state.forget(entity);
    if c.session.entities.contains_key(&entity) {
        let place = <[f64; 3]>::decode(&mut &*rest)?;
        c.state.places.insert(entity, place);
    }
    if types.key(kind) == Some(EntityType::ExperienceOrb) {
        let position = *rest.first_chunk().ok_or(MALFORMED)?;
        c.state.orb = Some(HeldOrb { entity, position });
        return Ok(Handled::Done);
    }
    let (hop, target) = (c.hop, c.target()?);
    map_added_entity(hop, &mut c.out, target, frame.body)
}

pub(crate) fn remove_entities(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    release_orb(c, None)?;
    for entity in removed_entities(frame.body)? {
        c.state.forget(entity);
    }
    Ok(Handled::Pass)
}

pub(crate) fn release_held_orb(
    c: &mut Ctx<'_, State>,
    _: Frame<'_>,
) -> Result<Handled, TranslateError> {
    release_orb(c, None)?;
    Ok(Handled::Pass)
}

fn move_entity(
    state: &mut State,
    entity: i32,
    to: impl FnOnce([f64; 3]) -> [f64; 3],
) -> Option<[f64; 3]> {
    state.repeats.remove(&entity);
    let place = state.places.get_mut(&entity)?;
    let from = *place;
    *place = to(from);
    Some(from)
}

pub(crate) fn position_sync(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (VarInt(entity), [position, motion], look, on_ground) =
        decode_whole::<(VarInt, [[f64; 3]; 2], [f32; 2], bool)>(frame.body)?;
    let is_far = |from: [f64; 3]| {
        let mut axes = from.iter().zip(position);
        axes.any(|(from, to)| (to - from).abs() > FAR_BLOCKS)
    };
    if move_entity(c.state, entity, |_| position).is_some_and(is_far) {
        let repeat = Repeat {
            position,
            motion,
            look,
            on_ground,
            clocks: 0,
        };
        c.state.repeats.insert(entity, repeat);
    }
    Ok(Handled::Pass)
}

pub(crate) fn relative_move(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (VarInt(entity), delta) = Decode::decode(&mut &*frame.body)?;
    move_entity(c.state, entity, |from| {
        position_delta::decode(from.into(), delta).into()
    });
    Ok(Handled::Pass)
}

pub(crate) fn teleport(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let packet = decode_whole::<ClientboundTeleportEntity>(frame.body)?;
    move_entity(c.state, packet.entity_id.0, |from| {
        let relatives = packet.relatives;
        relatives
            .resolve_position(from.into(), packet.position)
            .into()
    });
    Ok(Handled::Pass)
}

pub(crate) fn minecart_move(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let (VarInt(entity), VarInt(steps)) = Decode::decode(&mut input)?;
    let mut last = None;
    for _ in 0..steps {
        last = Some(MinecartStep::decode(&mut input)?.position);
    }
    move_entity(c.state, entity, |from| last.map_or(from, Into::into));
    Ok(Handled::Pass)
}

pub(crate) fn turn(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let (VarInt(entity), look, on_ground) = decode_whole::<(VarInt, [u8; 2], bool)>(frame.body)?;
    if let Some(repeat) = c.state.repeats.get_mut(&entity) {
        repeat.look = look.map(|angle| ByteAngle(angle).to_degrees());
        repeat.on_ground = on_ground;
    }
    Ok(Handled::Pass)
}

pub(crate) fn motion(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let (VarInt(entity), velocity) = decode_whole::<(VarInt, [i16; 3])>(frame.body)?;
    if let Some(repeat) = c.state.repeats.get_mut(&entity) {
        repeat.motion = LpVec3::from_legacy_velocity(velocity).0.into();
    }
    release_held_orb(c, frame)
}

pub fn clock(c: &mut Ctx<'_, State>) -> Result<(), TranslateError> {
    let due = c.state.repeats.extract_if(.., |_, repeat| {
        repeat.clocks = repeat.clocks.saturating_add(1);
        repeat.clocks >= REPEAT_CLOCKS
    });
    for (entity, repeat) in due {
        let vectors = [repeat.position, repeat.motion];
        let sync = (VarInt(entity), vectors, repeat.look, repeat.on_ground);
        c.out.edit(target_ids::ENTITY_POSITION_SYNC, &[], |e| {
            e.insert(&e.here(), &sync)
        })?;
        c.session.count_emulation();
    }
    Ok(())
}
