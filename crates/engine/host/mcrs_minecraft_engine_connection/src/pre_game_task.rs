use std::task::Poll;

use bevy_tasks::{AsyncComputeTaskPool, Task};
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

use crate::tick_wake::TickWake;

pub struct PreGameTask<T> {
    outcome: oneshot::Receiver<T>,
    _task: Task<()>,
}

impl<T: Send + 'static> PreGameTask<T> {
    pub fn spawn<W: FnOnce() -> T + Send + 'static>(wake: &TickWake, work: W) -> Result<Self, W> {
        let Some(pool) = AsyncComputeTaskPool::try_get() else {
            return Err(work);
        };
        let wake = wake.pre_game_waker();
        let (sender, outcome) = oneshot::channel();
        let task = pool.spawn(async move {
            let _ = sender.send(work());
            let _ = wake.try_send(());
        });
        Ok(Self {
            outcome,
            _task: task,
        })
    }

    pub fn poll(&mut self) -> Poll<Option<T>> {
        match self.outcome.try_recv() {
            Ok(outcome) => Poll::Ready(Some(outcome)),
            Err(TryRecvError::Empty) => Poll::Pending,
            Err(TryRecvError::Closed) => Poll::Ready(None),
        }
    }
}
