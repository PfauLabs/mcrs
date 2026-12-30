use std::hash::{BuildHasher, RandomState};
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread;

use async_task::{Builder, Runnable, ScheduleInfo, WithInfo};
use flume::{Receiver, Sender};

type ReadyStage = Runnable<Again>;

struct Again(Receiver<ReadyStage>);

#[derive(Clone, Debug)]
pub struct StagePool {
    homes: Box<[Sender<ReadyStage>]>,
    ready: Sender<ReadyStage>,
}

impl StagePool {
    #[must_use]
    pub fn new(name: &str, threads: NonZeroUsize) -> Self {
        let shared = (threads.get() / 2).max(1);
        let homes = threads.get().saturating_sub(shared);
        let homes = (0..homes).map(|index| {
            let (home, stages) = flume::bounded(0);
            spawn(format!("{name} home {index}"), stages);
            home
        });
        let homes = homes.collect();
        let (ready, stages) = flume::unbounded();
        for index in 0..shared {
            spawn(format!("{name} {index}"), stages.clone());
        }
        Self { homes, ready }
    }

    pub(crate) fn run<F>(&self, stage: impl FnOnce(OthersWait) -> F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let (keep, again) = flume::bounded(1);
        let ready = self.ready.clone();
        let home = self.any_home().clone();
        let schedule = move |stage: ReadyStage, info: ScheduleInfo| {
            let first = if info.woken_while_running && ready.is_empty() {
                &keep
            } else {
                &home
            };
            if let Err(busy) = first.try_send(stage) {
                let _ = ready.send(busy.into_inner());
            }
        };
        let stage = stage(OthersWait(self.ready.clone()));
        let (stage, task) = Builder::new()
            .metadata(Again(again))
            .spawn(|_| stage, WithInfo(schedule));
        stage.schedule();
        task.detach();
    }

    fn any_home(&self) -> &Sender<ReadyStage> {
        let random = RandomState::new().hash_one(self.homes.len()) as usize;
        random
            .checked_rem(self.homes.len())
            .and_then(|index| self.homes.get(index))
            .unwrap_or(&self.ready)
    }
}

pub(crate) struct OthersWait(Sender<ReadyStage>);

impl OthersWait {
    pub(crate) fn is_true(&self) -> bool {
        !self.0.is_empty()
    }
}

fn spawn(name: String, stages: Receiver<ReadyStage>) {
    let spawned = thread::Builder::new().name(name).spawn(move || {
        for stage in stages {
            run(stage);
        }
    });
    if let Err(error) = spawned {
        tracing::error!(%error, "a thread of the stage pool did not start");
    }
}

fn run(stage: ReadyStage) {
    let mut next = Some(stage);
    while let Some(stage) = next.take() {
        let Again(again) = stage.metadata();
        let again = again.clone();
        if catch_unwind(AssertUnwindSafe(|| stage.run())).is_err() {
            tracing::error!("a stage panicked; its pool thread goes on with the other stages");
        }
        next = again.try_recv().ok();
    }
}
