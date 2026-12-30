use mcrs_minecraft_chunk::{BLOCK_EVENT_HEAD, POSITION_BYTES};
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_protocol::{Decode, VarLong};
use mcrs_voxel::{SectionPos, SectionUpdate};

use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, MALFORMED, Records, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};

use crate::block_entity;
use mcrs_minecraft_protocol_clientbound::packet_ids::v775 as clientbound_target;
use mcrs_minecraft_protocol_layout::registry_ids::v776::NEW_ENTITY_BLOCKS;

pub(crate) fn block_update(
    hop: &HopContext,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let (mut head, mut input) = body.split_at_checked(POSITION_BYTES).ok_or(MALFORMED)?;
    let state = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
        .map_err(|_| MALFORMED)?;
    out.edit(
        clientbound_target::play_clientbound::BLOCK_UPDATE,
        body,
        |e| {
            e.bytes(POSITION_BYTES)?;
            e.map_var_int(&hop.down.block_state).map(drop)
        },
    )?;
    if block_entity::is_bed(state) {
        let position = mcrs_voxel::BlockPos::decode(&mut head).map_err(|_| MALFORMED)?;
        block_entity::bed_data(block_entity::bed_type(hop)?, out, position)?;
    }
    Ok(())
}

pub(crate) fn section_blocks_update(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let start = c.out.buf.len();
    let handled = mcrs_minecraft_protocol_translation_rules::section_blocks_update(c, frame)?;
    if handled == Handled::Unchanged {
        c.out.copy(c.target()?, frame.body)?;
    }
    let out = &mut c.out;
    let mut beds = false;
    let mut input = frame.body;
    let bed = block_entity::bed_type(c.hop)?;
    let section = SectionPos::decode(&mut input).map_err(|_| MALFORMED)?;
    let entries = usize::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
        .map_err(|_| MALFORMED)?;
    for _ in 0..entries {
        let VarLong(entry) = VarLong::decode(&mut input).map_err(|_| MALFORMED)?;
        let update = SectionUpdate::unpack(entry).ok_or(MALFORMED)?;
        if !block_entity::is_bed(update.state) {
            continue;
        }
        block_entity::bed_data(bed, out, section.block_at(update.local))?;
        beds = true;
    }
    if handled == Handled::Unchanged && !beds {
        out.buf.truncate(start);
        return Ok(handled);
    }
    Ok(Handled::Done)
}

pub(crate) fn block_event(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, out, body) = (c.hop, &mut *c.session, &mut c.out, frame.body);
    let mut input = body.get(BLOCK_EVENT_HEAD..).ok_or(MALFORMED)?;
    let block = u32::try_from(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0)
        .map_err(|_| MALFORMED)?;
    if NEW_ENTITY_BLOCKS.binary_search(&block).is_ok() {
        session.count_drop();
        return Ok(Handled::Done);
    }
    out.edit(
        clientbound_target::play_clientbound::BLOCK_EVENT,
        body,
        |e| {
            e.bytes(BLOCK_EVENT_HEAD)?;
            e.map_var_int(&hop.down.block).map(drop)
        },
    )?;
    Ok(Handled::Done)
}
