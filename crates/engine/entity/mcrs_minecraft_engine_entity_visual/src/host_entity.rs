use bevy_ecs::bundle::Bundle;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::world::DeferredWorld;
use mcrs_minecraft_engine_entity_data::insert_kind;
use mcrs_minecraft_entity_kind::FluidTest;
use mcrs_minecraft_entity_kind::LivingKind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::ShownHealth;
use mcrs_minecraft_entity_visual::{ClientEntity, Equipment, Living, Motion};
use mcrs_minecraft_motion_state::{Age, Transform};
use mcrs_minecraft_pose::Pose;
use uuid::Uuid;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(HostTick)]
#[component(on_insert = insert_host_kind)]
pub struct HostEntity;

fn insert_host_kind(mut world: DeferredWorld, context: HookContext) {
    let Some(&kind) = world.get::<EntityType>(context.entity) else {
        return;
    };
    insert_kind(world.commands().entity(context.entity), kind);
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostTick {
    #[default]
    Alone,
    After(Entity),
    Stopped,
    Held,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostOf(pub Entity);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraEntity;

const HOST_NETWORK_ID: i32 = i32::MIN;

pub const SNAP_DISTANCE: f64 = 64.0;

#[must_use]
pub fn host_living_entity(
    kind: EntityType,
    uuid: Uuid,
    transform: Transform,
) -> Option<impl Bundle> {
    let client = ClientEntity {
        network_id: HOST_NETWORK_ID,
        uuid,
    };
    LivingKind::of(kind)?;
    Some((
        HostEntity,
        client,
        kind,
        transform,
        Motion::new(transform, transform.translation),
        Age::new(0),
        Pose::default(),
        ShownHealth::default(),
        Living::new(transform.rotation.yaw()),
        Equipment::default(),
        FluidTest::BeforeMove,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;
    use mcrs_minecraft_entity_kind::kind;

    #[test]
    fn a_host_entity_has_the_kind_of_its_type() {
        let mut world = World::new();
        for (entity_type, expected) in [
            (EntityType::Player, (true, false)),
            (EntityType::Pig, (false, true)),
        ] {
            let host = host_living_entity(entity_type, Uuid::nil(), Transform::default()).unwrap();
            let host = world.spawn(host).id();
            world.flush();
            let host = world.entity(host);
            assert_eq!(
                (
                    host.contains::<kind::Player>(),
                    host.contains::<kind::Pig>()
                ),
                expected,
                "{entity_type:?}"
            );
        }
    }
}
