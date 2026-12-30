use std::task::Poll;

use bevy_tasks::{AsyncComputeTaskPool, Task};
use flume::Sender;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

pub struct WakingTask<T> {
    outcome: oneshot::Receiver<T>,
    _task: Task<()>,
}

struct WakeOnDrop(Sender<()>);

impl Drop for WakeOnDrop {
    fn drop(&mut self) {
        let _ = self.0.try_send(());
    }
}

impl<T: Send + 'static> WakingTask<T> {
    pub fn spawn<W: FnOnce() -> T + Send + 'static>(wake: Sender<()>, work: W) -> Result<Self, W> {
        let Some(pool) = AsyncComputeTaskPool::try_get() else {
            return Err(work);
        };
        let wake = WakeOnDrop(wake);
        let (sender, outcome) = oneshot::channel();
        let task = pool.spawn(async move {
            let _wake = wake;
            let _ = sender.send(work());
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
