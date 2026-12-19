use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_entity_tick::EntityState;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sensed<'a> {
    pub(crate) state: &'a EntityState,
    pub(crate) dying: bool,
    pub(crate) hits: Option<&'a HitRecordState>,
}

impl Sensed<'_> {
    pub(crate) fn is_alive(&self) -> bool {
        !self.dying
    }
}
