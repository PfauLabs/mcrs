use bevy_app::App;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use flume::{Receiver, Sender};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::jobs_plugin::{Job, JobsPlugin};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobPoint {
    TickStart,
    TickEnd,
}

#[derive(Resource, Default)]
pub struct DimensionJobs(Vec<JobSenders>);

struct JobSenders {
    dimension: ResourceKeyBuf<Dimension>,
    tick_start: Sender<Job>,
    tick_end: Sender<Job>,
}

pub struct JobAnswer<R>(Receiver<R>);

impl<R> JobAnswer<R> {
    pub fn take(self) -> Option<R> {
        self.0.try_recv().ok()
    }
}

impl DimensionJobs {
    pub fn add_to(app: &mut App, dimension: ResourceKeyBuf<Dimension>) {
        let (start_sender, tick_start) = flume::unbounded();
        let (end_sender, tick_end) = flume::unbounded();
        app.add_dimension_plugin_to(
            dimension.clone(),
            JobsPlugin {
                tick_start,
                tick_end,
            },
        );
        app.world_mut()
            .get_resource_or_init::<Self>()
            .0
            .push(JobSenders {
                dimension,
                tick_start: start_sender,
                tick_end: end_sender,
            });
    }

    pub fn send<R: Send + 'static>(
        &self,
        dimension: &ResourceKeyBuf<Dimension>,
        point: JobPoint,
        job: impl FnOnce(&mut World) -> R + Send + 'static,
    ) -> Option<JobAnswer<R>> {
        let senders = self.0.iter().find(|held| held.dimension == *dimension)?;
        let jobs = match point {
            JobPoint::TickStart => &senders.tick_start,
            JobPoint::TickEnd => &senders.tick_end,
        };
        let (answer, answered) = flume::bounded(1);
        let sent = jobs.send(Box::new(move |world| {
            let _ = answer.send(job(world));
        }));
        sent.ok().map(|()| JobAnswer(answered))
    }
}
