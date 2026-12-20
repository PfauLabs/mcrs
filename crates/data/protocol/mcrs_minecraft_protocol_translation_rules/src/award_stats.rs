use alloc::vec::Vec;

use mcrs_minecraft_predicate_key::stat_type_keys::StatType;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    Domain, Edits, HopContext, MALFORMED, Records, Registry, Remap, Remaps, SessionState,
    TranslateError,
};

const CUSTOM_STAT: &str = "minecraft:custom_stat";

struct Stat {
    kind: i32,
    id: u32,
    amount: i32,
}

pub fn award_stats_round_trip(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let registry = Registry::named(CUSTOM_STAT).ok_or(TranslateError::Internal)?;
    let custom = Remap::new(hop.newer, hop.older, Domain::Registry(registry))
        .map_err(|_| TranslateError::Internal)?;
    let custom_up = Remap::new(hop.older, hop.newer, Domain::Registry(registry))
        .map_err(|_| TranslateError::Internal)?;
    let (down, up) = (&hop.down, &hop.up);
    let mut input = body;
    let entries = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let mut kept: Vec<Stat> = Vec::new();
    let mut removed = 0u64;
    for _ in 0..entries {
        let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let value = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
            .map_err(|_| MALFORMED)?;
        let amount = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let stat_type = u16::try_from(kind)
            .ok()
            .and_then(StatType::from_protocol_id)
            .ok_or(MALFORMED)?;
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
        kept.push(Stat { kind, id, amount });
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    write_stats(&mut session.edits, target, &kept, out)?;
    session.count_degraded(removed);
    Ok(())
}

pub fn award_stats_merged(
    down: &Remaps,
    edits: &mut Edits,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let entries = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let mut kept: Vec<Stat> = Vec::new();
    for _ in 0..entries {
        let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let value = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
            .map_err(|_| MALFORMED)?;
        let amount = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let stat_type = u16::try_from(kind)
            .ok()
            .and_then(StatType::from_protocol_id)
            .ok_or(MALFORMED)?;
        let mapped = match stat_type {
            StatType::Mined => down.block.get(value),
            StatType::Crafted
            | StatType::Used
            | StatType::Broken
            | StatType::PickedUp
            | StatType::Dropped => down.item.get(value),
            StatType::Killed | StatType::KilledBy => down.entity_type.get(value),
            StatType::Custom => Some(value),
        };
        let Some(id) = mapped else { continue };
        match kept
            .iter_mut()
            .find(|stat| stat.kind == kind && stat.id == id)
        {
            Some(stat) => stat.amount = stat.amount.saturating_add(amount),
            None => kept.push(Stat { kind, id, amount }),
        }
    }
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    write_stats(edits, target, &kept, out)
}

fn write_stats(
    edits: &mut Edits,
    target: i32,
    kept: &[Stat],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(edits, target, &[], |e| {
        let here = e.here();
        let entries = i32::try_from(kept.len()).map_err(|_| TranslateError::Internal)?;
        e.insert(&here, &VarInt(entries))?;
        for stat in kept {
            let id = i32::try_from(stat.id).map_err(|_| TranslateError::Internal)?;
            e.insert(&here, &(VarInt(stat.kind), VarInt(id), VarInt(stat.amount)))?;
        }
        Ok(())
    })
}
