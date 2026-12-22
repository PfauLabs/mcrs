use mcrs_minecraft_damage::HitRecordState;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::{EntitySize, HeadLimits};
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sensed<'a> {
    pub(crate) id: EntityId,
    pub(crate) key: EntityUuid,
    pub(crate) size: EntitySize,
    pub(crate) head_limits: HeadLimits,
    pub(crate) body: &'a BodyState,
    pub(crate) orientation: Option<&'a OrientationState>,
    pub(crate) attributes: &'a AttributeInstances,
    pub(crate) dying: bool,
    pub(crate) hits: Option<&'a HitRecordState>,
}

impl Sensed<'_> {
    pub(crate) fn is_alive(&self) -> bool {
        !self.dying
    }
}
