use std::collections::VecDeque;
use std::collections::vec_deque::Drain;
use std::thread;

use flume::{Receiver, Sender};
use futures_lite::future::block_on;

use crate::inline_end::InlineEnd;
use crate::placement::Placement;
use crate::reply::Reply;
use crate::stage::Stage;
use crate::stage_host::StageHost;
use crate::thread_end::ThreadEnd;

pub struct Link<S: Stage> {
    far: FarEnd<S>,
    held: VecDeque<S::Output>,
    sent: u64,
    answered: u64,
}

enum FarEnd<S: Stage> {
    Inline { stage: S, end: InlineEnd<S> },
    Thread(ThreadLink<S>),
}

struct ThreadLink<S: Stage> {
    inputs: Sender<S::Input>,
    replies: Receiver<Reply<S::Output>>,
}

impl<S: Stage> Link<S> {
    pub fn new<'a>(stage: S, host: impl Into<StageHost<'a>>) -> Self {
        Self::place(stage, host.into(), None)
    }

    pub fn new_with_wake<'a>(stage: S, host: impl Into<StageHost<'a>>, wake: Sender<()>) -> Self {
        Self::place(stage, host.into(), Some(wake))
    }

    fn place(stage: S, host: StageHost<'_>, wake: Option<Sender<()>>) -> Self {
        let far = match host {
            StageHost::Placed(Placement::Inline) => FarEnd::Inline {
                stage,
                end: InlineEnd::new(),
            },
            StageHost::Placed(Placement::Thread) => {
                let (link, end) = apart(stage, wake);
                let spawned = thread::Builder::new()
                    .name(S::NAME.to_owned())
                    .spawn(move || block_on(end.run(|| false)));
                if let Err(error) = spawned {
                    tracing::error!(%error, stage = S::NAME, "the stage thread did not start");
                }
                FarEnd::Thread(link)
            }
            StageHost::Pool(pool) => {
                let (link, end) = apart(stage, wake);
                pool.run(|others_wait| end.run(move || others_wait.is_true()));
                FarEnd::Thread(link)
            }
        };
        Self {
            far,
            held: VecDeque::new(),
            sent: 0,
            answered: 0,
        }
    }

    pub fn send(&mut self, input: S::Input) {
        match &mut self.far {
            FarEnd::Inline { stage, .. } => stage.receive(input),
            FarEnd::Thread(link) => {
                if link.inputs.send(input).is_err() {
                    return;
                }
            }
        }
        self.sent = self.sent.wrapping_add(1);
    }

    fn take_in(&mut self) {
        match &mut self.far {
            FarEnd::Inline { stage, end } => {
                if self.answered == self.sent {
                    return;
                }
                end.run(stage, &mut self.held);
                if stage.is_idle() {
                    self.answered = self.sent;
                }
            }
            FarEnd::Thread(link) => {
                for reply in link.replies.try_iter() {
                    hold(&mut self.held, &mut self.answered, reply);
                }
            }
        }
    }

    pub async fn answered(&mut self) {
        loop {
            self.take_in();
            if self.is_answered() {
                return;
            }
            let FarEnd::Thread(link) = &self.far else {
                return;
            };
            let Ok(reply) = link.replies.recv_async().await else {
                return;
            };
            hold(&mut self.held, &mut self.answered, reply);
        }
    }

    pub fn outputs(&mut self) -> Drain<'_, S::Output> {
        self.take_in();
        self.held.drain(..)
    }

    #[must_use]
    pub fn has_replies(&self) -> bool {
        !self.held.is_empty()
            || match &self.far {
                FarEnd::Inline { .. } => !self.is_answered(),
                FarEnd::Thread(link) => !link.replies.is_empty(),
            }
    }

    #[must_use]
    pub fn is_answered(&self) -> bool {
        self.answered == self.sent
    }

    #[must_use]
    pub fn inline_stage(&self) -> Option<&S> {
        match &self.far {
            FarEnd::Inline { stage, .. } => Some(stage),
            FarEnd::Thread(_) => None,
        }
    }
}

fn hold<O>(held: &mut VecDeque<O>, answered: &mut u64, reply: Reply<O>) {
    match reply {
        Reply::Output(output) => held.push_back(output),
        Reply::Answered { seen } => *answered = seen,
    }
}

fn apart<S: Stage>(stage: S, wake: Option<Sender<()>>) -> (ThreadLink<S>, ThreadEnd<S>) {
    let (inputs, inputs_receiver) = flume::unbounded();
    let (replies_sender, replies) = flume::unbounded();
    let end = ThreadEnd::new(stage, inputs_receiver, replies_sender, wake);
    (ThreadLink { inputs, replies }, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::num::NonZeroUsize;

    use crate::stage::Step;
    use crate::stage_pool::StagePool;
    use crate::task_end::TaskOutcome;

    const ANSWERS: [Option<u8>; 4] = [None, None, Some(4), Some(8)];

    #[derive(Default)]
    struct Doubler {
        inputs: Vec<u8>,
        ended: Vec<Option<u8>>,
        open: usize,
    }

    impl Stage for Doubler {
        const NAME: &'static str = "doubler";
        type Input = u8;
        type Output = Option<u8>;
        type TaskOutput = u8;

        fn receive(&mut self, input: u8) {
            self.inputs.push(input);
        }

        fn finish(&mut self, outcome: TaskOutcome<u8>) {
            self.open -= 1;
            self.ended.push(match outcome {
                TaskOutcome::Finished { output, .. } => Some(output),
                TaskOutcome::Dropped { .. } => None,
            });
        }

        fn step(&mut self, step: &mut Step<'_, Self>) {
            for input in self.inputs.drain(..) {
                let end = step.begin_task();
                self.open += 1;
                if input % 2 == 0 {
                    thread::spawn(move || end.finish(input * 2));
                }
            }
            for ended in self.ended.drain(..) {
                step.emit(ended);
            }
        }

        fn has_work(&self) -> bool {
            !self.inputs.is_empty()
        }

        fn is_idle(&self) -> bool {
            self.open == 0 && self.inputs.is_empty() && self.ended.is_empty()
        }
    }

    #[derive(Default)]
    struct Endless {
        runs: bool,
    }

    impl Stage for Endless {
        const NAME: &'static str = "endless";
        type Input = ();
        type Output = ();
        type TaskOutput = ();

        fn receive(&mut self, (): ()) {
            self.runs = true;
        }

        fn step(&mut self, step: &mut Step<'_, Self>) {
            step.emit(());
        }

        fn has_work(&self) -> bool {
            self.runs
        }
    }

    fn pool(threads: usize) -> StagePool {
        StagePool::new("stages", NonZeroUsize::new(threads).unwrap())
    }

    fn doubler<'a>(host: impl Into<StageHost<'a>>) -> Link<Doubler> {
        let mut link = Link::new(Doubler::default(), host);
        for input in 1..=4 {
            link.send(input);
        }
        link
    }

    fn answers<'a>(host: impl Into<StageHost<'a>>) -> Vec<Option<u8>> {
        outputs_once_answered(doubler(host))
    }

    fn outputs_once_answered(mut link: Link<Doubler>) -> Vec<Option<u8>> {
        block_on(link.answered());
        assert!(
            link.is_answered(),
            "the far end resolved its wait unanswered"
        );
        let mut outputs: Vec<Option<u8>> = link.outputs().collect();
        outputs.sort_unstable();
        outputs
    }

    #[test]
    fn every_input_is_answered_with_the_outcome_of_its_task() {
        assert_eq!(answers(Placement::Inline), ANSWERS);
        assert_eq!(answers(Placement::Thread), ANSWERS);
        assert_eq!(answers(&pool(1)), ANSWERS);
        assert_eq!(answers(&pool(4)), ANSWERS);
    }

    #[test]
    fn more_stages_than_pool_threads_all_answer() {
        let pool = pool(2);
        let links: Vec<Link<Doubler>> = (0..32).map(|_| doubler(&pool)).collect();
        for link in links {
            assert_eq!(outputs_once_answered(link), ANSWERS);
        }
    }

    #[test]
    fn a_stage_with_endless_work_leaves_the_only_pool_thread_to_the_others() {
        let pool = pool(1);
        let (wake, woken) = flume::bounded(1);
        let mut endless = Link::new_with_wake(Endless::default(), &pool, wake);
        endless.send(());
        woken.recv().expect("the endless stage runs");

        assert_eq!(answers(&pool), ANSWERS);
        assert!(!endless.is_answered(), "the endless stage still has work");
    }

    #[test]
    fn a_far_end_wakes_the_near_end_once_its_outputs_wait() {
        fn check<'a>(host: impl Into<StageHost<'a>>) {
            let (wake, woken) = flume::bounded(1);
            let mut link = Link::new_with_wake(Doubler::default(), host, wake);
            link.send(2);

            woken.recv().expect("the far end wakes the near end");

            let outputs: Vec<Option<u8>> = link.outputs().collect();
            assert_eq!(outputs, [Some(4)]);
        }
        check(Placement::Thread);
        check(&pool(1));
    }

    #[test]
    fn the_far_end_stops_once_the_link_is_dropped() {
        fn check<'a>(host: impl Into<StageHost<'a>>) {
            let link = Link::new(Doubler::default(), host);
            let FarEnd::Thread(ThreadLink { replies, .. }) = &link.far else {
                panic!("the far end runs apart");
            };
            let replies = replies.clone();

            drop(link);

            assert!(
                replies.recv().is_err(),
                "the far end replied with nothing sent to it"
            );
        }
        check(Placement::Thread);
        check(&pool(1));
    }
}
