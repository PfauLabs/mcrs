use mcrs_minecraft_entity_kind::ClientMotion;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use uuid::Uuid;

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    require(crate::tick_run::TickRun, crate::seat::KindTicks)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientEntity {
    pub network_id: i32,
    pub uuid: Uuid,
}

#[must_use]
pub fn is_simulated(kind: EntityType) -> bool {
    matches!(ClientMotion::of(kind), ClientMotion::Simulated(_))
}
