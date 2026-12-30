use std::thread;

use flume::{Receiver, SendError, Sender, TryRecvError};
use futures_lite::future;

use crate::inline_end::InlineEnd;
use crate::reply::Reply;
use crate::stage::Stage;

pub(crate) struct ThreadEnd<S: Stage> {
    stage: S,
    end: InlineEnd<S>,
    inputs: Receiver<S::Input>,
    replies: Sender<Reply<S::Output>>,
    wake: Option<Sender<()>>,
    seen: u64,
    reported: u64,
}

impl<S: Stage> ThreadEnd<S> {
    pub(crate) fn new(
        stage: S,
        inputs: Receiver<S::Input>,
        replies: Sender<Reply<S::Output>>,
        wake: Option<Sender<()>>,
    ) -> Self {
        Self {
            stage,
            end: InlineEnd::new(),
            inputs,
            replies,
            wake,
            seen: 0,
            reported: 0,
        }
    }

    pub(crate) async fn run(mut self, others_wait: impl Fn() -> bool + Send) {
        loop {
            if self.is_ready() {
                if others_wait() {
                    future::yield_now().await;
                }
            } else if let Some(input) = self.end.wait_for(&mut self.stage, &self.inputs).await {
                self.receive(input);
            }
            loop {
                match self.inputs.try_recv() {
                    Ok(input) => self.receive(input),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if self.step().await.is_err() {
                return;
            }
        }
    }

    fn is_ready(&self) -> bool {
        self.stage.has_work() || !self.inputs.is_empty() || self.end.has_outcome()
    }

    fn receive(&mut self, input: S::Input) {
        self.seen = self.seen.wrapping_add(1);
        self.stage.receive(input);
    }

    async fn step(&mut self) -> Result<(), SendError<Reply<S::Output>>> {
        let mut emitted = false;
        for output in self.end.step(&mut self.stage) {
            emitted = true;
            self.replies.send_async(Reply::Output(output)).await?;
        }
        if emitted && let Some(wake) = &self.wake {
            let _ = wake.try_send(());
        }
        if self.seen != self.reported && self.stage.is_idle() {
            self.replies
                .send_async(Reply::Answered { seen: self.seen })
                .await?;
            self.reported = self.seen;
        }
        Ok(())
    }
}

impl<S: Stage> Drop for ThreadEnd<S> {
    fn drop(&mut self) {
        if thread::panicking() {
            tracing::error!(stage = S::NAME, "a panic stopped the stage");
        }
    }
}
