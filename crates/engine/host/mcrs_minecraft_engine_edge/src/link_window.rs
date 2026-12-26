use mcrs_minecraft_engine_session::PlayerSession;

const MIN_WINDOW_BYTES: usize = 16 * 1024 * 1024;

const QUEUE_TARGET_TICKS: f32 = 2.0;

const ANSWER_TICKS: usize = 20;

const BASE_RISE: f32 = 0.1;

const KEPT_WEIGHT: f32 = 0.75;

const KEPT_RATE: f32 = 0.97;

const FIRST_BATCH: u32 = 0;

const FAST_SHARE: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Columns(u32),
    Scenery(u32),
}

struct InFlight {
    session: PlayerSession,
    sent: Sent,
    bytes: usize,
    bytes_in_flight: usize,
    tick: u32,
}

#[derive(Clone, Copy, Default)]
struct Answers {
    bytes: f32,
    bytes_in_flight: f32,
}

pub(crate) struct LinkWindow {
    in_flight: Vec<InFlight>,
    bytes: usize,
    size: usize,
    answers: [Answers; ANSWER_TICKS],
    base_ticks: f32,
    bytes_per_tick: f32,
    now: u32,
}

impl Default for LinkWindow {
    fn default() -> Self {
        Self {
            in_flight: Vec::new(),
            bytes: 0,
            size: MIN_WINDOW_BYTES,
            answers: [Answers::default(); ANSWER_TICKS],
            base_ticks: ANSWER_TICKS as f32,
            bytes_per_tick: 0.0,
            now: 0,
        }
    }
}

impl LinkWindow {
    pub(crate) fn begin_tick(&mut self, is_answered: impl Fn(PlayerSession, Sent) -> bool) {
        self.now = self.now.wrapping_add(1);
        if self.in_flight.is_empty() {
            return;
        }
        let now = self.now;
        let was_full = self.bytes >= self.size;
        let answers = &mut self.answers;
        for ticks in answers.iter_mut() {
            ticks.bytes *= KEPT_WEIGHT;
            ticks.bytes_in_flight *= KEPT_WEIGHT;
        }
        let mut bytes = 0usize;
        self.in_flight.retain(|batch| {
            let ticks = now.wrapping_sub(batch.tick) as usize;
            let Some(same) = answers.get_mut(ticks.saturating_sub(1)) else {
                return false;
            };
            if is_answered(batch.session, batch.sent) {
                if batch.sent != Sent::Columns(FIRST_BATCH) {
                    let weight = batch.bytes as f32;
                    same.bytes += weight;
                    same.bytes_in_flight += weight * batch.bytes_in_flight as f32;
                }
                return false;
            }
            bytes = bytes.saturating_add(batch.bytes);
            true
        });
        self.bytes = bytes;
        self.resize(was_full);
    }

    fn resize(&mut self, was_full: bool) {
        let Some((ticks, bytes_in_flight)) = self.fast_answer() else {
            return;
        };
        let kept = if was_full { KEPT_RATE } else { 1.0 };
        self.bytes_per_tick = (self.bytes_per_tick * kept).max(bytes_in_flight / ticks);
        let queued_ticks = bytes_in_flight / self.bytes_per_tick;
        if ticks < self.base_ticks {
            self.base_ticks = ticks;
        } else if ticks >= queued_ticks + 1.0 {
            self.base_ticks += BASE_RISE * (ticks - self.base_ticks);
        }
        let size = self.bytes_per_tick * (self.base_ticks + QUEUE_TARGET_TICKS);
        self.size = (size as usize).max(MIN_WINDOW_BYTES);
    }

    fn fast_answer(&self) -> Option<(f32, f32)> {
        let wanted = self.answers.iter().map(|ticks| ticks.bytes).sum::<f32>() * FAST_SHARE;
        let mut seen = 0.0;
        let place = self.answers.iter().position(|ticks| {
            seen += ticks.bytes;
            ticks.bytes >= 1.0 && seen >= wanted
        })?;
        let answers = self.answers.get(place)?;
        Some(((place + 1) as f32, answers.bytes_in_flight / answers.bytes))
    }

    pub(crate) fn sent(&mut self, session: PlayerSession, sent: Sent, bytes: usize) {
        self.bytes = self.bytes.saturating_add(bytes);
        self.in_flight.push(InFlight {
            session,
            sent,
            bytes,
            bytes_in_flight: self.bytes,
            tick: self.now,
        });
    }

    #[must_use]
    pub(crate) fn room(&self) -> usize {
        self.size.saturating_sub(self.bytes)
    }
}
