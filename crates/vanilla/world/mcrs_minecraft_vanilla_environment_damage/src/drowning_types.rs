use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Res, ResMut};
use mcrs_minecraft_engine_damage::damage_type_id;
use mcrs_minecraft_entity_data_key::damage_type_keys::DROWN;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::entity_type_tag_keys::CAN_BREATHE_UNDER_WATER;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DrowningTypes {
    pub(crate) damage_type: Option<Id<DamageType>>,
    pub(crate) player_breathes_water: bool,
}

pub(crate) fn bake_drowning_types(
    registries: Res<CurrentRegistries>,
    mut types: ResMut<DrowningTypes>,
) {
    types.set_if_neq(DrowningTypes {
        damage_type: damage_type_id(&registries, DROWN),
        player_breathes_water: registries.is_tagged(EntityType::Player, CAN_BREATHE_UNDER_WATER),
    });
}
