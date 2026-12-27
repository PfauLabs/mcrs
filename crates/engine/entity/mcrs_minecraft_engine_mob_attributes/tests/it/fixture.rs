use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use glam::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::AttributeChanged;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_physics_fixtures::TestBlocks;

pub fn scene() -> TestScene {
    TestScene::empty(Tables::new(TestBlocks::new().table))
}

pub fn spawn_pig(scene: &mut TestScene, uuid: u128) -> Entity {
    spawn(scene, EntityType::Pig, uuid)
}

pub fn spawn(scene: &mut TestScene, entity_type: EntityType, uuid: u128) -> Entity {
    let start = BodyStart::at(DVec3::new(0.5, 64.0, 0.5));
    let mob = scene.spawn_mob(entity_type, uuid, start, Mob::default());
    tick(scene);
    mob
}

pub fn edit(
    scene: &mut TestScene,
    target: Entity,
    attribute: Attribute,
    edit: InstanceEdit,
) -> Vec<AttributeChanged> {
    scene
        .app
        .world_mut()
        .trigger(AttributeEdit::instance(target, attribute, edit));
    tick(scene)
}

pub fn tick(scene: &mut TestScene) -> Vec<AttributeChanged> {
    scene.step();
    scene
        .app
        .world_mut()
        .resource_mut::<Messages<AttributeChanged>>()
        .drain()
        .collect()
}
