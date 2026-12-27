use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::packet_ids::v776 as clientbound_v776;
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_chunk::{BIT_SET_WORD_BYTES, LIGHT_BIT_SETS, POSITION_BYTES};
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::nbt::without_nbt_budget;

use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Ctx;

use crate::body;
use crate::state::State;

const END_TAG: u8 = 0;

pub(crate) fn light_update(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.out.edit(
        clientbound_v776::play_clientbound::LIGHT_UPDATE,
        frame.body,
        |e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            light(e)
        },
    )?;
    Ok(Handled::Done)
}

pub(crate) fn block_entity_data(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let degraded = &mut session.counters.degraded;
    c.out
        .edit_changed(
            clientbound_v776::play_clientbound::BLOCK_ENTITY_DATA,
            frame.body,
            |e| {
                e.bytes(POSITION_BYTES)?;
                e.read::<VarInt>()?;
                nbt(e, degraded)
            },
        )
        .map(Handled::edited)
}

pub(crate) fn saved(tag: &mut NbtTag) -> u64 {
    match tag {
        NbtTag::Compound(compound) => body::WALK.compound(&body::HOVERS, compound),
        _ => 0,
    }
}

fn nbt(e: &mut Editor<'_, '_>, degraded: &mut u64) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    if rest.first() == Some(&END_TAG) {
        return e.bytes(1).map(drop);
    }
    let mut compound =
        without_nbt_budget(|| NbtCompound::decode(&mut rest)).map_err(|_| MALFORMED)?;
    let field = e.read_to(rest)?;
    *degraded = degraded.saturating_add(body::WALK.compound(&body::HOVERS, &mut compound));
    e.replace_changed(&field, &compound)
}

fn light(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    for _ in 0..LIGHT_BIT_SETS {
        bit_set(e)?;
    }
    Ok(())
}

pub(crate) fn bit_set(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let length = e.read::<VarInt>()?;
    let bytes = usize::try_from(length.value().0).map_err(|_| MALFORMED)?;
    let words = bytes
        .checked_div(BIT_SET_WORD_BYTES)
        .zip(bytes.checked_rem(BIT_SET_WORD_BYTES))
        .map(|(whole, part)| whole.saturating_add(usize::from(part != 0)))
        .ok_or(MALFORMED)?;
    e.replace(
        &length,
        &VarInt(i32::try_from(words).map_err(|_| MALFORMED)?),
    )?;
    for word in 0..words {
        let remaining = bytes.saturating_sub(word.saturating_mul(BIT_SET_WORD_BYTES));
        let word = e.bytes(remaining.min(BIT_SET_WORD_BYTES))?;
        let mut little = [0u8; BIT_SET_WORD_BYTES];
        for (slot, byte) in little.iter_mut().zip(*word.value()) {
            *slot = *byte;
        }
        e.replace(&word, &u64::from_le_bytes(little))?;
    }
    Ok(())
}
