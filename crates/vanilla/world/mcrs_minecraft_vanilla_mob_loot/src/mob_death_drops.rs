use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_engine_item::Placement;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_entity::{Cause, ItemEntity};
use mcrs_minecraft_vanilla_item_launch::{Form, ItemEntityCommandsExt, Launch};

#[derive(EntityEvent, Debug)]
pub struct MobDeathDrops {
    #[event_target]
    pub mob: Entity,
    pub uuid: EntityUuid,
    pub entity_type: EntityType,
    pub position: DVec3,
    pub source: DamageSource,
    pub stacks: Vec<Entity>,
}

pub(crate) struct ReleaseDrops(pub(crate) MobDeathDrops);

impl Command for ReleaseDrops {
    type Out = ();

    fn apply(self, world: &mut World) {
        let Self(mut drops) = self;
        let rolled = drops.stacks.clone();
        let launch = Launch {
            source: BirthSource::Entity(drops.uuid),
            form: Form::Default(drops.position),
            values: ItemEntity::with_pickup_delay(Cause::MobDrop.pickup_delay()),
        };
        world.trigger_ref(&mut drops);
        world.flush();
        for stack in rolled {
            if !drops.stacks.contains(&stack)
                && Placement::of(world, stack) == Some(Placement::Nowhere)
            {
                world.despawn(stack);
            }
        }
        for &stack in &drops.stacks {
            world.commands().entity(stack).launch_if_unplaced(launch);
        }
    }
}
