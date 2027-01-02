use flume::{Receiver, Sender};
use futures_lite::future;

use crate::task_end::{TaskEnd, TaskId, TaskOutcome};
use crate::waited::Waited;

pub(crate) struct Tasks<T> {
    sender: Sender<TaskOutcome<T>>,
    receiver: Receiver<TaskOutcome<T>>,
    next_id: u64,
    open: usize,
}

impl<T> Tasks<T> {
    pub(crate) fn new() -> Self {
        let (sender, receiver) = flume::unbounded();
        Self {
            sender,
            receiver,
            next_id: 0,
            open: 0,
        }
    }

    pub(crate) fn begin(&mut self) -> TaskEnd<T> {
        let id = TaskId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        self.open = self.open.saturating_add(1);
        TaskEnd::new(id, self.sender.clone())
    }

    pub(crate) async fn select<I>(&mut self, inputs: &Receiver<I>) -> Waited<I, TaskOutcome<T>> {
        let input = async {
            match inputs.recv_async().await {
                Ok(input) => Waited::Input(input),
                Err(_) => Waited::Closed,
            }
        };
        let outcome = async {
            match self.receiver.recv_async().await {
                Ok(outcome) => Waited::Outcome(outcome),
                Err(_) => Waited::Closed,
            }
        };
        let waited = future::or(input, outcome).await;
        if matches!(waited, Waited::Outcome(_)) {
            self.taken();
        }
        waited
    }

    pub(crate) fn has_outcome(&self) -> bool {
        !self.receiver.is_empty()
    }

    pub(crate) fn try_take(&mut self) -> Option<TaskOutcome<T>> {
        let outcome = self.receiver.try_recv().ok()?;
        self.taken();
        Some(outcome)
    }

    pub(crate) async fn wait(&mut self) -> Option<TaskOutcome<T>> {
        if self.open == 0 {
            return None;
        }
        let outcome = self.receiver.recv_async().await.ok()?;
        self.taken();
        Some(outcome)
    }

    fn taken(&mut self) {
        self.open = self.open.saturating_sub(1);
    }
}
