use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::Has;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_engine_dimension::EntityIdCounter;
use mcrs_minecraft_engine_entity_data::insert_kind;
use mcrs_minecraft_engine_entity_motion::insert_missing_motion;
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::has_kind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Transform;

pub(crate) fn complete_mob(
    add: On<Add<Mob>>,
    mobs: Query<(
        Option<&EntityType>,
        &Transform,
        Has<EntityUuid>,
        Has<MotionId>,
        Has<Attributes>,
    )>,
    network_ids: Option<Res<NetworkIds>>,
    mut ids: ResMut<EntityIdCounter>,
    mut commands: Commands,
) {
    let mob = add.event().entity;
    let Ok((entity_type, transform, has_uuid, has_id, has_attributes)) = mobs.get(mob) else {
        return;
    };
    let Some(&entity_type) = entity_type else {
        tracing::warn!(entity = ?mob, "a mob has no entity type; it does not move and no client sees it");
        return;
    };
    if !has_uuid || !has_kind(entity_type) {
        tracing::warn!(entity = ?mob, ?entity_type, has_uuid, "a mob has no UUID or no kind; no client sees it");
    }
    let mut spawned = commands.entity(mob);
    if !has_attributes && let Some(bases) = attribute_bases(entity_type) {
        spawn_attributes(spawned.reborrow(), AttributeInstances::new(bases));
    }
    if !has_id {
        let id = ids.allocate(|id| network_ids.as_ref().is_some_and(|live| live.is_live(id)));
        spawned.insert(MotionId(id));
    }
    insert_missing_motion(spawned.reborrow(), entity_type, transform);
    insert_kind(spawned, entity_type);
}
