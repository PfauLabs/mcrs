use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Res, ResMut};
use mcrs_minecraft_engine_damage::damage_type_id;
use mcrs_minecraft_entity_data_key::damage_type_keys::{IN_FIRE, LAVA, ON_FIRE};
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FireTypes {
    pub(crate) on_fire: Option<Id<DamageType>>,
    pub(crate) in_fire: Option<Id<DamageType>>,
    pub(crate) lava: Option<Id<DamageType>>,
}

pub(crate) fn bake_fire_types(registries: Res<CurrentRegistries>, mut types: ResMut<FireTypes>) {
    types.set_if_neq(FireTypes {
        on_fire: damage_type_id(&registries, ON_FIRE),
        in_fire: damage_type_id(&registries, IN_FIRE),
        lava: damage_type_id(&registries, LAVA),
    });
}
