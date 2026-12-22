use alloc::vec::Vec;

use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::{Decode, RawBytes, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, HopContext, MALFORMED, POSITION_BYTES, Part, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, DataEnd, DataEntry, DataPacket, Handled, OptionsLoss, Stacks, Walks, filter_entity_data,
    map_entity_value, map_particle,
};

use crate::body::HOVERS;
use crate::stack;
use crate::state::{Ghast, State, Tracked};

const UUID_BYTES: usize = 16;
const ANGLE_BYTES: usize = 3;
const VELOCITY_BYTES: usize = 6;
const VALUE_BYTES: usize = 8;
const FRAME_DIRECTION: u8 = 8;
const PAINTING_DIRECTION: u8 = 8;
const GHAST_BABY: u8 = 16;
const GHAST_LAST: u8 = 18;

pub(crate) fn add_entity(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, target) = (c.hop, c.target()?);
    let mut input = frame.body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    input = input.get(UUID_BYTES..).ok_or(MALFORMED)?;
    let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
    let types = hop.down.from.entity_types.ok_or(TranslateError::Internal)?;
    let tracked = match types.key(kind) {
        Some(EntityType::ItemFrame | EntityType::GlowItemFrame) => Some(Tracked::ItemFrame),
        Some(EntityType::Painting) => Some(Tracked::Painting),
        Some(EntityType::HappyGhast) => Some(Tracked::HappyGhast(Ghast::default())),
        _ => None,
    };
    match tracked {
        Some(tracked)
            if c.state.entities.contains_key(&entity)
                || c.state.entities.len() < c.session.entity_cap =>
        {
            c.state.entities.insert(entity, tracked);
        }
        Some(_) => {
            c.session.count_drop();
            let reached = &mut c.session.counters.entity_cap_reached;
            *reached = reached.saturating_add(1);
            return Ok(Handled::Done);
        }
        None => {
            c.state.entities.remove(&entity);
        }
    }
    let falling_block = hop.down.entity_type.from().falling_block();
    c.out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            e.read::<VarInt>()?;
            e.bytes(UUID_BYTES)?;
            e.map_var_int(&hop.down.entity_type)?;
            e.bytes(POSITION_BYTES)?;
            e.bytes(ANGLE_BYTES)?;
            if Some(kind) == falling_block {
                e.map_var_int(&hop.down.block_state)?;
            } else {
                e.read::<VarInt>()?;
            }
            e.bytes(VELOCITY_BYTES).map(drop)
        })
        .map(Handled::edited)
}

pub(crate) fn remove_entities(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    for _ in 0..count {
        let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        c.state.entities.remove(&entity);
    }
    Ok(Handled::Pass)
}

fn value(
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
            stack: stack::down,
            particle: |stacks, e| map_particle(stacks, e, stack::down, OptionsLoss::Counted),
        },
    )?;
    stacks.count(lost);
    Ok(())
}

fn shift<'a>(e: &mut Editor<'a, '_>, index: &Part<'a, u8>) -> Result<(), TranslateError> {
    e.replace(index, &index.value().saturating_sub(1))
}

pub(crate) fn entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, target) = (c.hop, c.target()?);
    let mut input = frame.body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let tracked = c.state.entities.get_mut(&entity);
    let mut baby = None;
    let packet = DataPacket {
        target,
        body: frame.body,
        untyped_from: None,
    };
    let kind = tracked.as_deref();
    let end = filter_entity_data(
        hop,
        c.session,
        &mut c.out,
        packet,
        |stacks, e, index| {
            let at = *index.value();
            let serializer = e.read::<VarInt>()?.value().0;
            if matches!(kind, Some(Tracked::HappyGhast(_)))
                && (GHAST_BABY..=GHAST_LAST).contains(&at)
            {
                if at == GHAST_BABY {
                    baby = Some(*e.read::<u8>()?.value() != 0);
                } else {
                    value(stacks, e, serializer)?;
                }
                return Ok(DataEntry::Removed);
            }
            value(stacks, e, serializer)?;
            Ok(match kind {
                Some(Tracked::ItemFrame) if at == FRAME_DIRECTION => DataEntry::Removed,
                Some(Tracked::Painting) if at == PAINTING_DIRECTION => DataEntry::Removed,
                Some(Tracked::ItemFrame | Tracked::Painting) if at > FRAME_DIRECTION => {
                    shift(e, index)?;
                    DataEntry::Kept
                }
                _ => DataEntry::Kept,
            })
        },
        |_, _| {},
    )?;
    let ghast = match tracked {
        Some(Tracked::HappyGhast(ghast)) => Some(ghast),
        Some(Tracked::ItemFrame | Tracked::Painting) => return Ok(Handled::Done),
        None => None,
    };
    let changed = ghast.and_then(|ghast| {
        let baby = baby.filter(|baby| *baby != ghast.baby)?;
        ghast.baby = baby;
        Some(ghast)
    });
    let changed = changed.map(|ghast| (ghast.shown_scale(), ghast.modifiers.clone()));
    match changed {
        Some((shown, modifiers)) => scale(c, entity, shown, &modifiers)?,
        None if end == DataEnd::Dropped => c.session.count_drop(),
        None => {}
    }
    Ok(Handled::Done)
}

fn scale_source(hop: &HopContext, id: u32) -> bool {
    hop.down
        .from
        .attributes
        .and_then(|attributes| attributes.key(id))
        == Some(Attribute::Scale)
}

fn scale(
    c: &mut Ctx<'_, State>,
    entity: i32,
    shown: f64,
    modifiers: &[u8],
) -> Result<(), TranslateError> {
    let attributes = c.hop.down.attribute.ok_or(TranslateError::Internal)?;
    let source = c
        .hop
        .down
        .from
        .attributes
        .and_then(|order| {
            order
                .names()
                .iter()
                .position(|name| *name == Attribute::Scale.as_static_str())
        })
        .and_then(|at| u32::try_from(at).ok())
        .ok_or(TranslateError::Internal)?;
    let attribute =
        VarInt(i32::try_from(attributes.map(source)?).map_err(|_| TranslateError::Internal)?);
    c.out
        .edit(&mut c.session.edits, target::UPDATE_ATTRIBUTES, &[], |e| {
            let here = e.here();
            e.insert(
                &here,
                &(
                    VarInt(entity),
                    VarInt(1),
                    (attribute, shown, RawBytes(modifiers)),
                ),
            )
        })
}

pub(crate) fn update_attributes(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, target) = (c.hop, c.target()?);
    let attributes = hop.down.attribute.ok_or(TranslateError::Internal)?;
    let mut input = frame.body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let mut ghast = match c.state.entities.get_mut(&entity) {
        Some(Tracked::HappyGhast(ghast)) => Some(ghast),
        _ => None,
    };
    let start = c.out.buf.len();
    let mut removed = 0u64;
    let mut kept = 0u32;
    let changed = c
        .out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            e.read::<VarInt>()?;
            let count = e.read::<VarInt>()?;
            for _ in 0..count.value().0 {
                let entry = e.span(|e| {
                    let field = e.read::<VarInt>()?;
                    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
                    let mapped = attributes.get(id);
                    if let Some(mapped) = mapped {
                        let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
                        if mapped != field.value().0 {
                            e.replace_var_int(&field, mapped)?;
                        }
                    }
                    let base = e.bytes(VALUE_BYTES)?;
                    let modifiers = e.rest();
                    for _ in 0..e.read::<VarInt>()?.value().0 {
                        let name = e.length()?;
                        e.bytes(*name.value())?;
                        e.bytes(VALUE_BYTES)?;
                        e.bytes(1)?;
                    }
                    if let Some(ghast) = ghast.as_deref_mut()
                        && scale_source(hop, id)
                    {
                        let value =
                            <[u8; VALUE_BYTES]>::try_from(*base.value()).map_err(|_| MALFORMED)?;
                        let used = modifiers.len().saturating_sub(e.rest().len());
                        ghast.scale = f64::from_be_bytes(value);
                        ghast.modifiers =
                            Vec::from(modifiers.get(..used).ok_or(TranslateError::Internal)?);
                        if ghast.baby {
                            e.replace(&base, &ghast.shown_scale())?;
                        }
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
            if removed > 0 {
                e.recount(&count, kept)?;
            }
            Ok(())
        })?;
    if removed > 0 && kept == 0 {
        c.out.buf.truncate(start);
        c.session.count_drop();
        return Ok(Handled::Done);
    }
    c.session.count_degraded(removed);
    Ok(Handled::edited(changed))
}
