use alloc::vec::Vec;

use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol::{RawBytes, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v770::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, EntityHead, Frame, HopContext, Part, TranslateError, removed_entities,
};
use mcrs_minecraft_protocol_translation_rules::{
    self as rules, Ctx, DataEnd, DataEntry, DataPacket, EntityRef, Handled, Stacks, Walks,
    entity_ref, filter_entity_data, map_added_entity, map_entity_value, map_particle,
};

use crate::body::NBT_RULES;
use crate::stack;
use crate::state::{Ghast, State};

const HANGING_DIRECTION: u8 = 8;
const GHAST_BABY: u8 = 16;
const GHAST_LAST: u8 = 18;

fn is_frame(kind: EntityType) -> bool {
    matches!(kind, EntityType::ItemFrame | EntityType::GlowItemFrame)
}

fn moves_indices(kind: EntityType) -> bool {
    is_frame(kind) || matches!(kind, EntityType::Painting | EntityType::HappyGhast)
}

pub(crate) fn add_entity(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, target) = (c.hop, c.target()?);
    let EntityHead { entity, kind, .. } = EntityHead::read(frame.body)?;
    let types = hop.down.from.entity_types.ok_or(TranslateError::Internal)?;
    c.state.ghasts.remove(&entity);
    let kind = types.key(kind);
    if kind.is_some_and(moves_indices) && !c.session.entities.contains(entity) {
        c.session.count_drop();
        return Ok(Handled::Done);
    }
    if kind == Some(EntityType::HappyGhast) {
        c.state.ghasts.insert(entity, Ghast::default());
    }
    map_added_entity(hop, &mut c.out, target, frame.body)
}

pub(crate) fn remove_entities(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    for entity in removed_entities(frame.body)? {
        c.state.ghasts.remove(&entity);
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
        &NBT_RULES,
        Walks {
            stack: stack::down,
            particle: |stacks, e| map_particle(stacks, e, stack::down),
        },
    )?;
    stacks.count(lost);
    Ok(())
}

fn shift<'a>(e: &mut Editor<'a, '_>, index: &Part<'a, u8>) -> Result<(), TranslateError> {
    e.replace(index, &index.value().saturating_sub(1))
}

fn hangs(kind: EntityType) -> bool {
    is_frame(kind) || kind == EntityType::Painting
}

pub(crate) fn data_index(kind: EntityType, index: u8) -> Option<u8> {
    let removed = match kind {
        EntityType::HappyGhast => (GHAST_BABY..=GHAST_LAST).contains(&index),
        _ => hangs(kind) && index == HANGING_DIRECTION,
    };
    let shift = u8::from(hangs(kind) && index > HANGING_DIRECTION);
    (!removed).then(|| index.saturating_sub(shift))
}

pub(crate) fn entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, target) = (c.hop, c.target()?);
    let EntityRef { entity, kind } = entity_ref(hop, c.session, frame.body)?;
    let mut baby = None;
    let packet = DataPacket {
        target,
        body: frame.body,
        untyped_from: None,
    };
    let hangs = kind.is_some_and(hangs);
    let end = filter_entity_data(
        hop,
        c.session,
        &mut c.out,
        packet,
        |stacks, e, index| {
            let at = *index.value();
            let serializer = e.read::<VarInt>()?.value().0;
            if kind == Some(EntityType::HappyGhast) && (GHAST_BABY..=GHAST_LAST).contains(&at) {
                if at == GHAST_BABY {
                    baby = Some(*e.read::<u8>()?.value() != 0);
                } else {
                    value(stacks, e, serializer)?;
                }
                return Ok(DataEntry::Removed);
            }
            value(stacks, e, serializer)?;
            if hangs && at == HANGING_DIRECTION {
                return Ok(DataEntry::Removed);
            }
            if hangs && at > HANGING_DIRECTION {
                shift(e, index)?;
            }
            Ok(DataEntry::Kept)
        },
        |_, _| {},
    )?;
    if hangs {
        return Ok(Handled::Done);
    }
    let changed = c.state.ghasts.get_mut(&entity).and_then(|ghast| {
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
        .and_then(|order| order.id(Attribute::Scale))
        .ok_or(TranslateError::Internal)?;
    let attribute =
        VarInt(i32::try_from(attributes.map(source)?).map_err(|_| TranslateError::Internal)?);
    c.out.edit(target::UPDATE_ATTRIBUTES, &[], |e| {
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
    rules::update_attributes(c, frame, |hop, state, e, entry| {
        if !scale_source(hop, entry.attribute) {
            return Ok(());
        }
        let Some(ghast) = state.ghasts.get_mut(&entry.entity) else {
            return Ok(());
        };
        ghast.scale = *entry.base.value();
        ghast.modifiers = Vec::from(entry.modifiers);
        if ghast.baby {
            e.replace(&entry.base, &ghast.shown_scale())?;
        }
        Ok(())
    })
}
