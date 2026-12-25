use std::num::NonZeroUsize;

use bevy_tasks::{TaskPool, TaskPoolBuilder};

#[derive(Debug)]
pub struct StagePool {
    tasks: TaskPool,
}

impl StagePool {
    #[must_use]
    pub fn new(name: &str, threads: NonZeroUsize) -> Self {
        Self {
            tasks: TaskPoolBuilder::new()
                .thread_name(name.to_owned())
                .num_threads(threads.get())
                .build(),
        }
    }

    pub(crate) fn run(&self, stage: impl Future<Output = ()> + Send + 'static) {
        self.tasks.spawn(stage).detach();
    }
}
