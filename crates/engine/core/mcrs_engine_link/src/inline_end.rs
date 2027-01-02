use std::collections::VecDeque;
use std::vec::Drain;

use flume::Receiver;

use crate::stage::{Stage, Step};
use crate::tasks::Tasks;
use crate::waited::Waited;

pub struct InlineEnd<S: Stage> {
    tasks: Tasks<S::TaskOutput>,
    outputs: Vec<S::Output>,
}

impl<S: Stage> Default for InlineEnd<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Stage> InlineEnd<S> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            tasks: Tasks::new(),
            outputs: Vec::new(),
        }
    }

    pub fn step(&mut self, stage: &mut S) -> Drain<'_, S::Output> {
        while let Some(outcome) = self.tasks.try_take() {
            stage.finish(outcome);
        }
        stage.step(&mut Step::new(&mut self.outputs, &mut self.tasks));
        self.outputs.drain(..)
    }

    pub async fn wait(&mut self, stage: &mut S) -> bool {
        let Some(outcome) = self.tasks.wait().await else {
            return false;
        };
        stage.finish(outcome);
        true
    }

    pub(crate) async fn run(&mut self, stage: &mut S, held: &mut VecDeque<S::Output>) {
        loop {
            held.extend(self.step(stage));
            if stage.has_work() {
                continue;
            }
            if stage.is_idle() {
                return;
            }
            if !self.wait(stage).await {
                return;
            }
        }
    }

    pub(crate) fn has_outcome(&self) -> bool {
        self.tasks.has_outcome()
    }

    pub(crate) async fn wait_for(
        &mut self,
        stage: &mut S,
        inputs: &Receiver<S::Input>,
    ) -> Option<S::Input> {
        match self.tasks.select(inputs).await {
            Waited::Input(input) => Some(input),
            Waited::Outcome(outcome) => {
                stage.finish(outcome);
                None
            }
            Waited::Closed => None,
        }
    }
}
