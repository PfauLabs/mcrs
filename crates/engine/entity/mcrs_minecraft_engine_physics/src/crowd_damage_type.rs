use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_damage::damage_type_id;
use mcrs_minecraft_entity_data_key::damage_type_keys::CRAMMING;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CrowdDamageType(pub(crate) Option<Id<DamageType>>);

pub(crate) fn find_crowd_damage_type(
    mut found: ResMut<CrowdDamageType>,
    registries: Res<CurrentRegistries>,
) {
    found.set_if_neq(CrowdDamageType(damage_type_id(&registries, CRAMMING)));
}
