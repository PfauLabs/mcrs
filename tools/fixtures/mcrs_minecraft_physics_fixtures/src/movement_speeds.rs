use core::iter;

use mcrs_minecraft_attribute_key::{AttributeModifier, Modifier, ValueRange, fold};
use mcrs_minecraft_entity::SPRINT_MODIFIER;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MovementSpeeds {
    pub(crate) walking: f64,
    pub(crate) sprinting: f64,
}

#[must_use]
pub(crate) fn movement_speeds<'a, I>(base: f64, modifiers: I, range: ValueRange) -> MovementSpeeds
where
    I: IntoIterator<Item = AttributeModifier<'a>>,
    I::IntoIter: Clone,
{
    let others = modifiers
        .into_iter()
        .filter(|modifier| modifier.id != SPRINT_MODIFIER.id)
        .map(Modifier::from);
    let sprint = Modifier::from(SPRINT_MODIFIER);
    MovementSpeeds {
        walking: range.clamp(fold(base, others.clone())),
        sprinting: range.clamp(fold(base, others.chain(iter::once(sprint)))),
    }
}
