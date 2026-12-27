use mcrs_minecraft_entity_key::EntityUuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HurtBy {
    pub attacker: EntityUuid,
    pub tick: u64,
}
