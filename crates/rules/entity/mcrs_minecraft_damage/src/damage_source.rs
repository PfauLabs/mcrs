use glam::DVec3;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::Cause;
use mcrs_minecraft_resource_id::Id;

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct DamageSource {
    pub damage_type: Id<DamageType>,
    pub cause: Cause,
    pub position: Option<DVec3>,
    pub by_creative_player: bool,
}

impl DamageSource {
    #[must_use]
    pub const fn of(damage_type: Id<DamageType>) -> Self {
        Self {
            damage_type,
            cause: Cause {
                causing: None,
                direct: None,
            },
            position: None,
            by_creative_player: false,
        }
    }
}
