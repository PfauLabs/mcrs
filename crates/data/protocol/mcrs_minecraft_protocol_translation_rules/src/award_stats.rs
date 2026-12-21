use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{Edits, Frame, MALFORMED, Records, TranslateError};

use crate::{Ctx, Handled};

const STAT_BYTES: usize = 12;

#[derive(Clone, Copy)]
struct Stat {
    kind: i32,
    id: u32,
    amount: i32,
}

impl Stat {
    fn to_bytes(self) -> [u8; STAT_BYTES] {
        let [a, b, c, d] = self.kind.to_le_bytes();
        let [e, f, g, h] = self.id.to_le_bytes();
        let [i, j, k, l] = self.amount.to_le_bytes();
        [a, b, c, d, e, f, g, h, i, j, k, l]
    }

    fn from_bytes(record: &[u8; STAT_BYTES]) -> Self {
        let [a, b, c, d, e, f, g, h, i, j, k, l] = *record;
        Self {
            kind: i32::from_le_bytes([a, b, c, d]),
            id: u32::from_le_bytes([e, f, g, h]),
            amount: i32::from_le_bytes([i, j, k, l]),
        }
    }
}

pub fn award_stats_round_trip<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let hop = c.hop;
    let session = &mut *c.session;
    let out = &mut c.out;
    let (down, up) = (&hop.down, &hop.up);
    let custom = down.custom_stat.ok_or(TranslateError::Internal)?;
    let custom_up = up.custom_stat.ok_or(TranslateError::Internal)?;
    let mut input = frame.body;
    let entries = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    session.scratch.clear();
    let mut removed = 0u64;
    for _ in 0..entries {
        let (
            stat_type,
            Stat {
                kind,
                id: value,
                amount,
            },
        ) = next_stat(&mut input)?;
        let (to, back) = match stat_type {
            StatType::Mined => (&down.block, &up.block),
            StatType::Crafted
            | StatType::Used
            | StatType::Broken
            | StatType::PickedUp
            | StatType::Dropped => (&down.item, &up.item),
            StatType::Killed | StatType::KilledBy => (&down.entity_type, &up.entity_type),
            StatType::Custom => (&custom, &custom_up),
        };
        let Some(id) = to.get(value).filter(|id| back.get(*id) == Some(value)) else {
            removed = removed.saturating_add(1);
            continue;
        };
        session
            .scratch
            .extend_from_slice(&Stat { kind, id, amount }.to_bytes());
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let (records, _) = session.scratch.as_chunks::<STAT_BYTES>();
    write_stats(
        &mut session.edits,
        target,
        records.len(),
        records.iter().map(Stat::from_bytes),
        out,
    )?;
    session.count_degraded(removed);
    Ok(Handled::Done)
}

pub fn award_stats_merged<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let custom = c.hop.down.custom_stat.ok_or(TranslateError::Internal)?;
    award_stats_merged_with(c, frame, |value| custom.get(value))
}

pub fn award_stats_merged_with<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    custom: impl Fn(u32) -> Option<u32>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let down = &c.hop.down;
    let session = &mut *c.session;
    let (edits, scratch) = (&mut session.edits, &mut session.scratch);
    let out = &mut c.out;
    let mut input = frame.body;
    let entries = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    scratch.clear();
    let mut removed = 0u64;
    for _ in 0..entries {
        let (
            stat_type,
            Stat {
                kind,
                id: value,
                amount,
            },
        ) = next_stat(&mut input)?;
        let mapped = match stat_type {
            StatType::Mined => down.block.get(value),
            StatType::Crafted
            | StatType::Used
            | StatType::Broken
            | StatType::PickedUp
            | StatType::Dropped => down.item.get(value),
            StatType::Killed | StatType::KilledBy => down.entity_type.get(value),
            StatType::Custom => custom(value),
        };
        let Some(id) = mapped else {
            removed = removed.saturating_add(1);
            continue;
        };
        let (records, _) = scratch.as_chunks_mut::<STAT_BYTES>();
        match records.iter_mut().find(|record| {
            let stat = Stat::from_bytes(record);
            stat.kind == kind && stat.id == id
        }) {
            Some(record) => {
                let mut stat = Stat::from_bytes(record);
                stat.amount = stat.amount.saturating_add(amount);
                *record = stat.to_bytes();
            }
            None => scratch.extend_from_slice(&Stat { kind, id, amount }.to_bytes()),
        }
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let (records, _) = scratch.as_chunks::<STAT_BYTES>();
    write_stats(
        edits,
        target,
        records.len(),
        records.iter().map(Stat::from_bytes),
        out,
    )?;
    session.count_degraded(removed);
    Ok(Handled::Done)
}

fn next_stat(input: &mut &[u8]) -> Result<(StatType, Stat), TranslateError> {
    let kind = VarInt::decode(input).map_err(|_| MALFORMED)?.0;
    let id =
        u32::try_from(VarInt::decode(input).map_err(|_| MALFORMED)?.0).map_err(|_| MALFORMED)?;
    let amount = VarInt::decode(input).map_err(|_| MALFORMED)?.0;
    let stat_type = u16::try_from(kind)
        .ok()
        .and_then(StatType::from_protocol_id)
        .ok_or(MALFORMED)?;
    Ok((stat_type, Stat { kind, id, amount }))
}

fn write_stats(
    edits: &mut Edits,
    target: i32,
    count: usize,
    kept: impl Iterator<Item = Stat>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(edits, target, &[], |e| {
        let here = e.here();
        let entries = i32::try_from(count).map_err(|_| TranslateError::Internal)?;
        e.insert(&here, &VarInt(entries))?;
        for stat in kept {
            let id = i32::try_from(stat.id).map_err(|_| TranslateError::Internal)?;
            e.insert(&here, &(VarInt(stat.kind), VarInt(id), VarInt(stat.amount)))?;
        }
        Ok(())
    })
}
