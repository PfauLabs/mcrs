use std::time::Duration;

use mcrs_minecraft_protocol::{ConnectionState, Decode, Packet, common, configuration, game};
use tokio::sync::watch;
use tokio::time::{Interval, MissedTickBehavior, interval_at};

use crate::Instant;
use crate::outbound::WirePhase;
use crate::session_end::EndReason;

const STEP: Duration = Duration::from_secs(1);
const CHALLENGE_STEPS: u32 = 15;
const ENTRY_STEPS: u32 = 25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Challenge {
    payload: i64,
    sent: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Answer {
    payload: i64,
    pub(crate) latency: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Beat {
    Wait,
    Challenge,
    TimedOut,
}

pub(crate) struct Heartbeat {
    phase: WirePhase,
    steps: u32,
    timer: Interval,
    challenge: watch::Sender<Option<Challenge>>,
    answer: watch::Receiver<Option<Answer>>,
    reader_blocked: watch::Receiver<bool>,
}

pub(crate) struct AnswerCheck {
    challenge: watch::Receiver<Option<Challenge>>,
    answer: watch::Sender<Option<Answer>>,
}

pub(crate) fn heartbeat(
    answer: watch::Sender<Option<Answer>>,
    reader_blocked: watch::Receiver<bool>,
) -> (Heartbeat, AnswerCheck) {
    let (challenge_sender, challenge) = watch::channel(None);
    let mut timer = interval_at(tokio::time::Instant::now() + STEP, STEP);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    (
        Heartbeat {
            phase: WirePhase::Login,
            steps: 0,
            timer,
            challenge: challenge_sender,
            answer: answer.subscribe(),
            reader_blocked,
        },
        AnswerCheck { challenge, answer },
    )
}

impl Heartbeat {
    pub(crate) fn follow(&mut self, phase: WirePhase) {
        if self.phase != phase {
            self.phase = phase;
            self.steps = 0;
            self.timer.reset();
        }
    }

    pub(crate) async fn beat(&mut self) -> Beat {
        self.timer.tick().await;
        self.step()
    }

    pub(crate) fn challenge(&mut self) -> i64 {
        let payload = rand::random();
        self.challenge.send_replace(Some(Challenge {
            payload,
            sent: Instant::now(),
        }));
        payload
    }

    fn step(&mut self) -> Beat {
        let limit = match self.phase {
            WirePhase::Login | WirePhase::Acknowledgement => return Beat::Wait,
            WirePhase::Configuration | WirePhase::Game => CHALLENGE_STEPS,
            WirePhase::Entry => ENTRY_STEPS,
        };
        if self.application_stalls() && self.phase != WirePhase::Entry {
            return Beat::Wait;
        }
        self.steps = self.steps.saturating_add(1);
        if self.steps < limit {
            return Beat::Wait;
        }
        self.steps = 0;
        let challenged = self.challenge.borrow().map(|challenge| challenge.payload);
        let answered = self.answer.borrow().map(|answer| answer.payload);
        if self.phase == WirePhase::Entry || challenged != answered {
            Beat::TimedOut
        } else {
            Beat::Challenge
        }
    }

    fn application_stalls(&mut self) -> bool {
        let blocked = self.reader_blocked.borrow_and_update();
        *blocked && !blocked.has_changed()
    }
}

impl AnswerCheck {
    pub(crate) fn received(
        &self,
        state: ConnectionState,
        id: i32,
        body: &[u8],
        at: Instant,
    ) -> Result<(), EndReason> {
        let answers = match state {
            ConnectionState::Configuration => id == configuration::ServerboundKeepAlive::ID,
            ConnectionState::Game => id == game::ServerboundKeepAlive::ID,
            ConnectionState::Handshaking | ConnectionState::Status | ConnectionState::Login => {
                false
            }
        };
        if !answers {
            return Ok(());
        }
        let mut rest = body;
        let Ok(common::KeepAlive { payload }) = common::KeepAlive::decode(&mut rest) else {
            return Ok(());
        };
        let last = *self.answer.borrow();
        let awaited = self
            .challenge
            .borrow()
            .filter(|challenge| Some(challenge.payload) != last.map(|last| last.payload));
        match awaited {
            Some(challenge) if challenge.payload == payload => {
                let round_trip = at.saturating_duration_since(challenge.sent);
                let previous = last.map_or(Duration::ZERO, |last| last.latency);
                let latency = previous.saturating_mul(3).saturating_add(round_trip) / 4;
                self.answer.send_replace(Some(Answer { payload, latency }));
                Ok(())
            }
            _ => Err(EndReason::UnexpectedKeepAlive),
        }
    }
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug)]
    enum Event {
        Steps(u32),
        Stalled(u32),
        Flooded(u32),
        Enter(WirePhase),
        Answer,
        Wrong,
    }

    fn run(events: &[Event]) -> Result<Vec<WirePhase>, EndReason> {
        let (full, reader_blocked) = watch::channel(false);
        let (mut heartbeat, check) = heartbeat(watch::channel(None).0, reader_blocked);
        heartbeat.follow(WirePhase::Configuration);
        let mut state = ConnectionState::Configuration;
        let mut challenged = Vec::new();
        for &event in events {
            let steps = match event {
                Event::Steps(steps) | Event::Stalled(steps) | Event::Flooded(steps) => steps,
                Event::Enter(phase) => {
                    heartbeat.follow(phase);
                    if phase == WirePhase::Game {
                        state = ConnectionState::Game;
                    }
                    continue;
                }
                Event::Answer | Event::Wrong => {
                    let last = heartbeat.challenge.borrow().map_or(0, |last| last.payload);
                    let payload = last ^ i64::from(matches!(event, Event::Wrong));
                    let id = match state {
                        ConnectionState::Game => game::ServerboundKeepAlive::ID,
                        _ => configuration::ServerboundKeepAlive::ID,
                    };
                    check.received(state, id, &payload.to_be_bytes(), Instant::now())?;
                    continue;
                }
            };
            full.send_replace(!matches!(event, Event::Steps(_)));
            for _ in 0..steps {
                if matches!(event, Event::Flooded(_)) {
                    full.send_replace(true);
                }
                match heartbeat.step() {
                    Beat::Wait => {}
                    Beat::Challenge => {
                        heartbeat.challenge();
                        challenged.push(heartbeat.phase);
                    }
                    Beat::TimedOut => return Err(EndReason::Timeout),
                }
            }
        }
        Ok(challenged)
    }

    #[test]
    fn a_challenge_goes_out_each_interval_and_none_before_the_entry() {
        use Event::{Answer, Enter, Flooded, Stalled, Steps, Wrong};
        use WirePhase::{Acknowledgement, Configuration, Entry, Game};
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        let cases: [(&[Event], _); 16] = [
            (&[Enter(Acknowledgement), Steps(100)], Ok(vec![])),
            (&[Steps(14)], Ok(vec![])),
            (&[Steps(29)], Ok(vec![Configuration])),
            (&[Steps(30)], Err(EndReason::Timeout)),
            (
                &[Steps(15), Stalled(100), Steps(13)],
                Ok(vec![Configuration]),
            ),
            (&[Steps(15), Flooded(15)], Err(EndReason::Timeout)),
            (&[Enter(Entry), Flooded(25)], Err(EndReason::Timeout)),
            (&[Enter(Entry), Stalled(25)], Err(EndReason::Timeout)),
            (
                &[Steps(18), Answer, Steps(12)],
                Ok(vec![Configuration, Configuration]),
            ),
            (&[Steps(15), Wrong], Err(EndReason::UnexpectedKeepAlive)),
            (&[Answer], Err(EndReason::UnexpectedKeepAlive)),
            (
                &[Steps(15), Answer, Answer],
                Err(EndReason::UnexpectedKeepAlive),
            ),
            (&[Steps(14), Enter(Entry), Steps(24)], Ok(vec![])),
            (&[Enter(Entry), Steps(25)], Err(EndReason::Timeout)),
            (
                &[
                    Steps(15),
                    Enter(Entry),
                    Answer,
                    Steps(24),
                    Enter(Game),
                    Steps(14),
                ],
                Ok(vec![Configuration]),
            ),
            (
                &[Enter(Entry), Steps(24), Enter(Game), Steps(15), Answer],
                Ok(vec![Game]),
            ),
        ];
        for (events, expected) in cases {
            assert_eq!(run(events), expected, "{events:?}");
        }
    }
}
