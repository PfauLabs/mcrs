use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::Placement;

use crate::ItemEntityCommandsExt;
use crate::Launch;

pub struct ReleaseDrops<E> {
    pub event: E,
    pub stacks: fn(&E) -> &[Entity],
    pub launch: Launch,
}

impl<E> Command for ReleaseDrops<E>
where
    E: Event,
    for<'a> E::Trigger<'a>: Default,
{
    type Out = ();

    fn apply(self, world: &mut World) {
        let Self {
            mut event,
            stacks,
            launch,
        } = self;
        let offered: Vec<Entity> = stacks(&event).to_vec();
        world.trigger_ref(&mut event);
        world.flush();
        let kept = stacks(&event);
        for stack in offered {
            if !kept.contains(&stack) && Placement::of(world, stack) == Some(Placement::Nowhere) {
                world.despawn(stack);
            }
        }
        for &stack in kept {
            world.commands().entity(stack).launch_if_unplaced(launch);
        }
    }
}
