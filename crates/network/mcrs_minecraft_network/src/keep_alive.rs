use std::sync::Arc;
use std::time::Duration;

use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::login::ServerboundLoginAcknowledged;
use mcrs_minecraft_protocol::{ConnectionState, Decode, Packet, common, configuration, game};
use tokio::sync::{mpsc, watch};
use tokio::time::{Interval, MissedTickBehavior, interval_at};

use crate::Instant;
use crate::session_end::EndReason;
use crate::writer_signal::WriterSignal;

const STEPS: u32 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Challenge {
    pub(crate) state: ConnectionState,
    pub(crate) payload: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Send,
    TimedOut,
}

#[derive(Debug)]
struct KeepAlive {
    state: ConnectionState,
    steps: u32,
    awaited: Option<(i64, Instant)>,
}

impl KeepAlive {
    fn new() -> Self {
        Self::entering(ConnectionState::Login)
    }

    fn entering(state: ConnectionState) -> Self {
        Self {
            state,
            steps: 0,
            awaited: None,
        }
    }

    fn step(&mut self) -> Step {
        if self.state == ConnectionState::Login {
            return Step::Wait;
        }
        self.steps = self.steps.saturating_add(1);
        if self.steps < STEPS {
            return Step::Wait;
        }
        self.steps = 0;
        if self.awaited.is_some() {
            Step::TimedOut
        } else {
            Step::Send
        }
    }

    fn sent(&mut self, payload: i64, at: Instant) -> Challenge {
        self.awaited = Some((payload, at));
        Challenge {
            state: self.state,
            payload,
        }
    }

    fn received(
        &mut self,
        id: i32,
        body: &[u8],
        at: Instant,
    ) -> Result<Option<Duration>, EndReason> {
        let answer = match self.state {
            ConnectionState::Login if id == ServerboundLoginAcknowledged::ID => {
                *self = Self::entering(ConnectionState::Configuration);
                return Ok(None);
            }
            ConnectionState::Configuration if id == ServerboundFinishConfiguration::ID => {
                *self = Self::entering(ConnectionState::Game);
                return Ok(None);
            }
            ConnectionState::Game if id == ServerboundConfigurationAcknowledged::ID => {
                *self = Self::entering(ConnectionState::Configuration);
                return Ok(None);
            }
            ConnectionState::Configuration => id == configuration::ServerboundKeepAlive::ID,
            ConnectionState::Game => id == game::ServerboundKeepAlive::ID,
            _ => false,
        };
        if !answer {
            return Ok(None);
        }
        let mut rest = body;
        let Ok(common::KeepAlive { payload }) = common::KeepAlive::decode(&mut rest) else {
            return Ok(None);
        };
        match self.awaited.take() {
            Some((awaited, sent)) if awaited == payload => {
                Ok(Some(at.saturating_duration_since(sent)))
            }
            _ => Err(EndReason::Timeout),
        }
    }
}

pub(crate) struct Heartbeat {
    keep_alive: KeepAlive,
    timer: Interval,
    challenges: mpsc::Sender<Challenge>,
    writer: Arc<WriterSignal>,
    round_trip: watch::Sender<Option<Duration>>,
}

impl Heartbeat {
    pub(crate) fn new(
        interval: Duration,
        challenges: mpsc::Sender<Challenge>,
        writer: Arc<WriterSignal>,
        round_trip: watch::Sender<Option<Duration>>,
    ) -> Self {
        let step = (interval / STEPS).max(Duration::from_millis(1));
        let mut timer = interval_at(tokio::time::Instant::now() + step, step);
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Self {
            keep_alive: KeepAlive::new(),
            timer,
            challenges,
            writer,
            round_trip,
        }
    }

    pub(crate) async fn beat(&mut self) -> Result<(), EndReason> {
        self.timer.tick().await;
        match self.keep_alive.step() {
            Step::Wait => {}
            Step::Send => {
                let challenge = self.keep_alive.sent(rand::random(), Instant::now());
                let _ = self.challenges.try_send(challenge);
                self.writer.wake();
            }
            Step::TimedOut => return Err(EndReason::Timeout),
        }
        Ok(())
    }

    pub(crate) fn received(&mut self, id: i32, body: &[u8], at: Instant) -> Result<(), EndReason> {
        let state = self.keep_alive.state;
        if let Some(round_trip) = self.keep_alive.received(id, body, at)? {
            self.round_trip.send_replace(Some(round_trip));
        }
        if self.keep_alive.state != state {
            self.timer.reset();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: i64 = 7;
    const LATE: Duration = Duration::from_millis(20);

    #[derive(Clone, Copy, Debug)]
    enum Event {
        Steps(u32),
        Answer(i64),
        Finished,
    }

    fn run(events: &[Event]) -> Result<(Vec<ConnectionState>, Option<Duration>), EndReason> {
        let sent = Instant::now();
        let mut keep_alive = KeepAlive::entering(ConnectionState::Configuration);
        let mut challenged = Vec::new();
        let mut round_trip = None;
        for &event in events {
            match event {
                Event::Steps(steps) => {
                    for _ in 0..steps {
                        match keep_alive.step() {
                            Step::Wait => {}
                            Step::Send => challenged.push(keep_alive.sent(ANSWER, sent).state),
                            Step::TimedOut => return Err(EndReason::Timeout),
                        }
                    }
                }
                Event::Answer(payload) => {
                    let id = match keep_alive.state {
                        ConnectionState::Game => game::ServerboundKeepAlive::ID,
                        _ => configuration::ServerboundKeepAlive::ID,
                    };
                    let body = payload.to_be_bytes();
                    round_trip = keep_alive.received(id, &body, sent + LATE)?.or(round_trip);
                }
                Event::Finished => {
                    keep_alive.received(ServerboundFinishConfiguration::ID, &[], sent)?;
                }
            }
        }
        Ok((challenged, round_trip))
    }

    #[test]
    fn a_challenge_goes_out_each_interval_and_its_answer_is_due_in_the_next() {
        use ConnectionState::{Configuration, Game};
        use Event::{Answer, Finished, Steps};
        let timeout = Err(EndReason::Timeout);
        let cases: [(&[Event], _); 8] = [
            (&[Steps(STEPS - 1)], Ok((vec![], None))),
            (&[Steps(2 * STEPS - 1)], Ok((vec![Configuration], None))),
            (&[Steps(2 * STEPS)], timeout.clone()),
            (
                &[Steps(STEPS + 3), Answer(ANSWER), Steps(STEPS - 3)],
                Ok((vec![Configuration; 2], Some(LATE))),
            ),
            (&[Steps(STEPS), Answer(ANSWER + 1)], timeout.clone()),
            (&[Answer(ANSWER)], timeout),
            (
                &[Steps(STEPS - 1), Finished, Steps(STEPS - 1)],
                Ok((vec![], None)),
            ),
            (
                &[Steps(STEPS - 1), Finished, Steps(STEPS), Answer(ANSWER)],
                Ok((vec![Game], Some(LATE))),
            ),
        ];
        for (events, expected) in cases {
            assert_eq!(run(events), expected, "{events:?}");
        }
    }
}
