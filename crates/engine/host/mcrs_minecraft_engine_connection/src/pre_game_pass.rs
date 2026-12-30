use bevy_app::{App, MainScheduleOrder, Update};
use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::{IntoScheduleConfigs, ScheduleLabel, SingleThreadedExecutor, SystemSet};
use bevy_ecs::world::World;

use crate::TickWake;

pub const PRE_GAME_FRAMES_PER_TICK: usize = 16;

#[derive(ScheduleLabel, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PreGamePass;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, SystemSet)]
pub enum NetworkSet {
    SpawnConnections,
    AnswerClients,
    ReadPackets,
    FinishLogins,
    StartConfiguration,
    PrepareJoins,
    RefreshStatus,
}

#[derive(Component, Debug)]
#[component(storage = "SparseSet")]
pub struct PreGame {
    pub(crate) frames_left: usize,
}

impl Default for PreGame {
    fn default() -> Self {
        Self {
            frames_left: PRE_GAME_FRAMES_PER_TICK,
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PassMoment {
    #[default]
    InTick,
    BetweenTicks,
}

pub fn add_pre_game_pass(app: &mut App) {
    if app.world().contains_resource::<PassMoment>() {
        return;
    }
    app.init_resource::<TickWake>();
    app.init_resource::<PassMoment>();
    app.edit_schedule(PreGamePass, |pass| {
        pass.set_executor(SingleThreadedExecutor::new());
        pass.configure_sets(
            (
                NetworkSet::SpawnConnections,
                (
                    NetworkSet::ReadPackets,
                    NetworkSet::FinishLogins,
                    NetworkSet::StartConfiguration,
                    NetworkSet::PrepareJoins,
                )
                    .chain()
                    .in_set(NetworkSet::AnswerClients),
            )
                .chain(),
        );
    });
    if let Some(mut order) = app.world_mut().get_resource_mut::<MainScheduleOrder>() {
        order.insert_before(Update, PreGamePass);
    }
}

pub fn run_pre_game_pass(world: &mut World) {
    world.insert_resource(PassMoment::BetweenTicks);
    if let Err(error) = world.try_run_schedule(PreGamePass) {
        tracing::warn!("the packets before the game state wait for the tick: {error}");
    }
    world.insert_resource(PassMoment::InTick);
}
