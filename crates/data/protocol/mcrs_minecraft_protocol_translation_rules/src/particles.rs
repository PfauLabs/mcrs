use crate::stack::Stacks;
use crate::{Ctx, DownWalk, Handled};
use mcrs_minecraft_particle::{OptionsForm, skip_options};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, MALFORMED, Part, SoundHolder, TranslateError, sound_holder,
};

pub fn particle_options(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    id: u32,
    stack: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let table = stacks
        .remaps()
        .from
        .particles
        .ok_or(TranslateError::Internal)?;
    let Some(form) = table.form(id) else {
        return Ok(());
    };
    match form {
        OptionsForm::BlockState => e.map_var_int(&stacks.remaps().block_state).map(drop),
        OptionsForm::Stack => stack(stacks, e),
        _ => {
            let mut rest = e.rest();
            let before = rest.len();
            skip_options(form, &mut rest).map_err(|_| MALFORMED)?;
            e.bytes(before - rest.len()).map(drop)
        }
    }
}

pub fn map_particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    stack: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, |stacks, e, id| {
        particle_options(stacks, e, id, stack)
    })
}

pub fn map_particle_with(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    options: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>, u32) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    let mapped = stacks.remaps().particle_type.wire(id)?;
    e.replace_var_int(&field, mapped)?;
    options(stacks, e, id)
}

pub fn level_particles<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    particle: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let DownWalk {
        mut stacks,
        edits,
        out,
        ..
    } = c.down_walk();
    let head = stacks
        .remaps()
        .from
        .level_particles_head
        .ok_or(TranslateError::Internal)?;
    out.edit(edits, target, frame.body, |e| {
        e.bytes(head)?;
        particle(&mut stacks, e)?;
        if !e.rest().is_empty() {
            return Err(MALFORMED);
        }
        Ok(())
    })?;
    Ok(Handled::Done)
}

pub fn explode<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    explosion: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let DownWalk {
        mut stacks,
        edits,
        out,
        ..
    } = c.down_walk();
    out.edit(edits, target, frame.body, |e| explosion(&mut stacks, e))?;
    Ok(Handled::Done)
}

pub fn map_sound(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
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
    let mapped = sound_holder(&stacks.remaps().sound_event, id)?;
    let direct = replace_holder(e, &holder, mapped)?;
    stacks.count(u64::from(direct));
    Ok(())
}

pub(crate) fn replace_holder<'a>(
    e: &mut Editor<'a, '_>,
    holder: &Part<'a, VarInt>,
    mapped: SoundHolder,
) -> Result<bool, TranslateError> {
    if mapped != SoundHolder::Id(holder.value().0) {
        e.replace(holder, &mapped)?;
    }
    Ok(matches!(mapped, SoundHolder::Direct(_)))
}
