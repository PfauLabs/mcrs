use bevy_app::{App, First, Last, Plugin};
use bevy_ecs::message::MessageUpdateSystems;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy_ecs::world::World;
use flume::Receiver;

pub(crate) type Job = Box<dyn FnOnce(&mut World) + Send>;

#[derive(SystemSet, Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct TickEndJobs;

#[derive(Resource, Clone)]
pub(crate) struct JobsPlugin {
    pub(crate) tick_start: Receiver<Job>,
    pub(crate) tick_end: Receiver<Job>,
}

impl Plugin for JobsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone());
        app.add_systems(First, run_start_jobs.before(MessageUpdateSystems));
        app.add_systems(Last, run_end_jobs.in_set(TickEndJobs));
    }
}

fn run_start_jobs(world: &mut World) {
    let jobs = world.resource::<JobsPlugin>().tick_start.clone();
    jobs.try_iter().for_each(|job| job(world));
}

fn run_end_jobs(world: &mut World) {
    let jobs = world.resource::<JobsPlugin>().tick_end.clone();
    jobs.try_iter().for_each(|job| job(world));
}
