use std::mem;
use std::time::Duration;

use mcrs_minecraft_protocol::{ConnectionState, Packet, common, configuration, game};
use mcrs_minecraft_wire::Decode;
use tokio::sync::watch;
use tokio::time::{Interval, MissedTickBehavior, interval_at};

use crate::Instant;
use crate::outbound::WirePhase;
use crate::session_end::EndReason;
use crate::traffic::{LinkState, update};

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
    link: watch::Sender<LinkState>,
    seen_reader_waits: u32,
}

pub(crate) struct AnswerCheck {
    link: watch::Sender<LinkState>,
}

pub(crate) fn heartbeat(link: watch::Sender<LinkState>) -> (Heartbeat, AnswerCheck) {
    let mut timer = interval_at(tokio::time::Instant::now() + STEP, STEP);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    (
        Heartbeat {
            phase: WirePhase::Login,
            steps: 0,
            timer,
            link: link.clone(),
            seen_reader_waits: 0,
        },
        AnswerCheck { link },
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
        let challenge = Challenge {
            payload,
            sent: Instant::now(),
        };
        update(&self.link, |link| link.challenge = Some(challenge));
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
        if self.phase == WirePhase::Entry || self.awaits_answer() {
            Beat::TimedOut
        } else {
            Beat::Challenge
        }
    }

    fn application_stalls(&mut self) -> bool {
        let link = self.link.borrow();
        let seen = mem::replace(&mut self.seen_reader_waits, link.reader_wait_count);
        link.reader_waits && seen == link.reader_wait_count
    }

    fn awaits_answer(&self) -> bool {
        let link = self.link.borrow();
        let challenged = link.challenge.map(|challenge| challenge.payload);
        challenged != link.answer.map(|answer| answer.payload)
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
        let (challenge, last) = {
            let link = self.link.borrow();
            (link.challenge, link.answer)
        };
        let awaited =
            challenge.filter(|challenge| Some(challenge.payload) != last.map(|last| last.payload));
        match awaited {
            Some(challenge) if challenge.payload == payload => {
                let round_trip = at.saturating_duration_since(challenge.sent);
                let previous = last.map_or(Duration::ZERO, |last| last.latency);
                let latency = previous.saturating_mul(3).saturating_add(round_trip) / 4;
                let answer = Answer { payload, latency };
                update(&self.link, |link| link.answer = Some(answer));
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
        let link = watch::Sender::<LinkState>::default();
        let (mut heartbeat, check) = heartbeat(link.clone());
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
                    let last = link.borrow().challenge.map_or(0, |last| last.payload);
                    let payload = last ^ i64::from(matches!(event, Event::Wrong));
                    let id = match state {
                        ConnectionState::Game => game::ServerboundKeepAlive::ID,
                        _ => configuration::ServerboundKeepAlive::ID,
                    };
                    check.received(state, id, &payload.to_be_bytes(), Instant::now())?;
                    continue;
                }
            };
            match event {
                Event::Steps(_) => update(&link, |link| link.reader_waits = false),
                _ => update(&link, LinkState::count_reader_wait),
            }
            for _ in 0..steps {
                if matches!(event, Event::Flooded(_)) {
                    update(&link, LinkState::count_reader_wait);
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
