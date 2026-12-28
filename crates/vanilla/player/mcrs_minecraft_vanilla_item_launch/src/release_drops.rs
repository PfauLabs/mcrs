use bevy_ecs::event::Event;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::Placement;

use crate::DropStacks;
use crate::ItemEntityCommandsExt;
use crate::Launch;

pub struct ReleaseDrops<E> {
    pub event: E,
    pub stacks: fn(&E) -> &DropStacks,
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
        world.trigger_ref(&mut event);
        world.flush();
        let stacks = stacks(&event);
        for stack in stacks.removed() {
            if Placement::of(world, stack) == Some(Placement::Nowhere) {
                world.despawn(stack);
            }
        }
        for &stack in stacks {
            world.commands().entity(stack).launch_if_unplaced(launch);
        }
    }
}
