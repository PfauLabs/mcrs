use mcrs_minecraft_protocol::{Encode, RawBytes, VarInt};
use mcrs_minecraft_protocol_clientbound::head;
use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, Remap, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks, award_stats_merged};

use crate::data::SOURCE_ONLY_SOUNDS;
use crate::particle;

pub(crate) fn explode(c: &mut Ctx<'_, ()>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut stacks = Stacks::new(
        &c.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    c.out
        .edit(&mut session.edits, target::EXPLODE, frame.body, |e| {
            explosion(&mut stacks, e)
        })
        .map(|()| Handled::Done)
}

fn explosion(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    e.bytes(head::EXPLOSION_CENTER_BYTES)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(head::KNOCKBACK_BYTES)?;
    }
    particle::particle(stacks, e)?;
    map_sound(e, &down.sound_event)?;
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

pub(crate) fn level_particles(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut stacks = Stacks::new(
        &c.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    particle::level_particles(&mut stacks, &mut session.edits, frame.body, &mut c.out)
        .map(|()| Handled::Done)
}

pub(crate) fn award_stats(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    award_stats_merged(
        &c.hop.down,
        &mut session.edits,
        &mut session.scratch,
        target::AWARD_STATS,
        frame.body,
        &mut c.out,
        Some,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn sound(c: &mut Ctx<'_, ()>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    sound_packet(c, target::SOUND, frame.body)
}

pub(crate) fn sound_entity(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    sound_packet(c, target::SOUND_ENTITY, frame.body)
}

fn sound_packet(c: &mut Ctx<'_, ()>, id: i32, body: &[u8]) -> Result<Handled, TranslateError> {
    let sounds = &c.hop.down.sound_event;
    c.out
        .edit(&mut c.session.edits, id, body, |e| map_sound(e, sounds))
        .map(|()| Handled::Done)
}

fn map_sound(e: &mut Editor<'_, '_>, remap: &Remap) -> Result<(), TranslateError> {
    let holder = e.read::<VarInt>()?;
    if holder.value().0 == 0 {
        let length = e.length()?;
        e.bytes(*length.value())?;
        if e.read::<u8>()?.value() != &0 {
            e.bytes(4)?;
        }
        return Ok(());
    }
    let id = u32::try_from(holder.value().0.wrapping_sub(1)).map_err(|_| MALFORMED)?;
    match remap.get(id) {
        Some(target) => {
            let target = i32::try_from(target).map_err(|_| TranslateError::Internal)?;
            e.replace(
                &holder,
                &VarInt(target.checked_add(1).ok_or(TranslateError::Internal)?),
            )
        }
        None => {
            let [key] = SOURCE_ONLY_SOUNDS;
            let mut direct = alloc::vec::Vec::new();
            VarInt(0)
                .encode(&mut direct)
                .map_err(|_| TranslateError::Internal)?;
            VarInt(i32::try_from(key.len()).map_err(|_| TranslateError::Internal)?)
                .encode(&mut direct)
                .map_err(|_| TranslateError::Internal)?;
            direct.extend_from_slice(key.as_bytes());
            direct.push(0);
            e.replace(&holder, &RawBytes(&direct))
        }
    }
}
