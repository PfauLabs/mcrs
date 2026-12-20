use core::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_entity_visual::{ClientEntityTick, ServerTicking};

use crate::tick::{consume_step, run_world_ticks, tick_entities};
use crate::ticking_area::TickingArea;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldTicks;

pub struct EntityTickPlugin<A: TickingArea>(PhantomData<fn() -> A>);

impl<A: TickingArea> Default for EntityTickPlugin<A> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<A: TickingArea> Plugin for EntityTickPlugin<A> {
    fn build(&self, app: &mut App) {
        app.init_resource::<ServerTicking>()
            .configure_sets(FixedUpdate, WorldTicks.run_if(run_world_ticks))
            .add_systems(
                FixedUpdate,
                (tick_entities::<A>, consume_step)
                    .chain()
                    .in_set(ClientEntityTick)
                    .in_set(WorldTicks),
            );
    }
}
