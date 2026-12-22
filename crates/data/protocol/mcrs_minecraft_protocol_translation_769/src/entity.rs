use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_field::EntityDataKind;
use mcrs_minecraft_protocol_field::entity::METADATA_END;
use mcrs_minecraft_protocol_layout::registry_ids::v769::{cat_variant, frog_variant};
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, HolderId, HopContext, MALFORMED, Part, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, DataEnd, DataEntry, DataPacket, Handled, OptionsLoss, Stacks, Walks, entity_ref,
    filter_entity_data, insert_packet, map_entity_value, map_particle,
};

use crate::body::HOVERS;
use crate::configuration::{CAT_VARIANT, FROG_VARIANT};
use crate::orbs;
use crate::stack::RULES;
use crate::state::{Mount, State};

pub(crate) const BYTE_SERIALIZER: i32 = 0;
const VAR_INT_SERIALIZER: i32 = 1;
const STRING_SERIALIZER: i32 = 4;
pub(crate) const BOOLEAN_SERIALIZER: i32 = 8;
pub(crate) const PIG_SADDLE_INDEX: u8 = 17;
pub(crate) const STRIDER_SADDLE_INDEX: u8 = 19;
pub(crate) const HORSE_FLAGS_INDEX: u8 = 17;
pub(crate) const SADDLED_BIT: u8 = 0x04;
const ORB_VALUE_INDEX: u8 = 8;
const CART_BLOCK_INDEX: u8 = 11;
const CART_OFFSET_INDEX: u8 = 12;
const CART_SHOWN_INDEX: u8 = 13;
const CHEST_OFFSET: i32 = 8;
const HOPPER_OFFSET: i32 = 1;
const CART_OFFSET: i32 = 6;
const DEFAULT_CAT: &str = "minecraft:black";
const DEFAULT_FROG: &str = "minecraft:temperate";
const MOOSHROOMS: [&str; 2] = ["red", "brown"];

pub(crate) fn is_horse(kind: EntityType) -> bool {
    matches!(
        kind,
        EntityType::Horse
            | EntityType::Donkey
            | EntityType::Mule
            | EntityType::SkeletonHorse
            | EntityType::ZombieHorse
            | EntityType::Camel
    )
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
    holders: &'r [HolderId],
    entity: i32,
    kind: EntityType,
    index: u8,
    serializer: Part<'a, VarInt>,
}

pub(crate) fn entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let found = entity_ref(c.session, frame.body)?;
    let orb_held = c.state.orb.is_some_and(|orb| orb.entity == found.entity);
    if !orb_held {
        orbs::release(c, None)?;
    }
    let kind = if orb_held {
        Some(EntityType::ExperienceOrb)
    } else {
        found.kind
    };
    let holders: Vec<HolderId> = match kind {
        Some(EntityType::Cat | EntityType::Frog) => c.session.writer_facts.get().holder_ids.clone(),
        _ => Vec::new(),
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
                holders: &holders,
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
    orbs::release(c, value)?;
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
            return mooshroom(e, &row.serializer);
        }
        (EntityType::Cat, 19, Some(EntityDataKind::CatVariant)) => {
            let keys = &cat_variant::KEYS;
            variant(e, row.holders, CAT_VARIANT, keys, DEFAULT_CAT)?;
        }
        (EntityType::Frog, 17, Some(EntityDataKind::FrogVariant)) => {
            let keys = &frog_variant::KEYS;
            variant(e, row.holders, FROG_VARIANT, keys, DEFAULT_FROG)?;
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

fn mooshroom<'a>(
    e: &mut Editor<'a, '_>,
    serializer: &Part<'a, VarInt>,
) -> Result<(), TranslateError> {
    let variant = e.read::<VarInt>()?;
    let name = usize::try_from(variant.value().0)
        .ok()
        .and_then(|id| MOOSHROOMS.get(id))
        .ok_or(MALFORMED)?;
    e.replace_var_int(serializer, STRING_SERIALIZER)?;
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
    cart_block(stacks, e, index, &row.serializer, offset)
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
    serializer: &Part<'a, VarInt>,
    offset: i32,
) -> Result<(), TranslateError> {
    let block = e.read::<VarInt>()?;
    let id = u32::try_from(block.value().0).map_err(|_| MALFORMED)?;
    if id == 0 {
        e.replace(index, &CART_SHOWN_INDEX)?;
        e.replace(serializer, &VarInt(BOOLEAN_SERIALIZER))?;
        return e.replace(&block, &false);
    }
    e.replace(serializer, &VarInt(VAR_INT_SERIALIZER))?;
    let states = stacks.remaps().block_state;
    e.replace_var_int(&block, states.wire(id)?)?;
    let shown = (CART_SHOWN_INDEX, VarInt(BOOLEAN_SERIALIZER), true);
    if e.rest().first() == Some(&CART_OFFSET_INDEX) {
        e.insert(&block, &shown)
    } else {
        let offset = (
            CART_OFFSET_INDEX,
            VarInt(VAR_INT_SERIALIZER),
            VarInt(offset),
        );
        e.insert(&block, &(offset, shown))
    }
}

fn variant(
    e: &mut Editor<'_, '_>,
    holders: &[HolderId],
    registry: &str,
    older: &[&str],
    default: &str,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let mut input = field.bytes();
    let id = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let id = u32::try_from(id).map_err(|_| MALFORMED)?;
    let key = holders
        .iter()
        .find(|holder| holder.registry == registry && holder.id == id)
        .map(|holder| holder.key.as_str());
    let place = |key: &str| older.iter().position(|known| *known == key);
    let mapped = key
        .and_then(place)
        .or_else(|| place(default))
        .ok_or(TranslateError::Internal)?;
    let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
    e.replace(&field, &VarInt(mapped))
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
            particle: |stacks, e| {
                map_particle(stacks, e, |s, e| RULES.down(s, e), OptionsLoss::Counted)
            },
        },
    )?;
    stacks.count(lost);
    Ok(())
}
