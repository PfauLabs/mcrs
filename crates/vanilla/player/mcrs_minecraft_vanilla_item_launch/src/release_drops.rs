use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::Placement;
use smallvec::SmallVec;

use crate::DropStacks;
use crate::ItemEntityCommandsExt;
use crate::Launch;

pub struct ReleaseDrops<E, F> {
    pub stacks: SmallVec<[Entity; 1]>,
    pub event: F,
    pub held: fn(&mut E) -> &mut DropStacks,
    pub launch: Launch,
}

impl<E, F> Command for ReleaseDrops<E, F>
where
    E: Event,
    F: FnOnce(DropStacks) -> E + Send + 'static,
    for<'a> E::Trigger<'a>: Default,
{
    type Out = ();

    fn apply(self, world: &mut World) {
        let Self {
            stacks,
            event,
            held,
            launch,
        } = self;
        let mut event = event(DropStacks::new(stacks));
        world.trigger_ref(&mut event);
        world.flush();
        let stacks = held(&mut event);
        for stack in stacks.removed() {
            if Placement::of(world, stack) == Some(Placement::Nowhere) {
                world.despawn(stack);
            }
        }
        for &stack in &*stacks {
            if Placement::of(world, stack) == Some(Placement::Nowhere) {
                world.commands().entity(stack).launch(launch);
                world.flush();
            }
        }
    }
}
