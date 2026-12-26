use mcrs_minecraft_engine_session::PlayerSession;

const WINDOW_TICKS: usize = 5;

const MIN_WINDOW_BYTES: usize = 128 * 1024 * 1024;

const GROWTH_DIVISOR: usize = 8;

const DECAY_DIVISOR: usize = 32;

const ANSWER_TICKS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Columns(u32),
    Scenery(u32),
}

struct InFlight {
    session: PlayerSession,
    sent: Sent,
    bytes: usize,
    tick: u32,
}

#[derive(Default)]
pub(crate) struct LinkWindow {
    in_flight: Vec<InFlight>,
    bytes: usize,
    answered: [usize; WINDOW_TICKS],
    peak: usize,
    now: u32,
}

impl LinkWindow {
    pub(crate) fn begin_tick(&mut self, is_answered: impl Fn(PlayerSession, Sent) -> bool) {
        self.now = self.now.wrapping_add(1);
        let now = self.now;
        let mut answered = 0usize;
        let mut waiting = 0usize;
        self.in_flight.retain(|batch| {
            if is_answered(batch.session, batch.sent) {
                answered = answered.saturating_add(batch.bytes);
                return false;
            }
            let waits = now.wrapping_sub(batch.tick) < ANSWER_TICKS;
            if waits {
                waiting = waiting.saturating_add(batch.bytes);
            }
            waits
        });
        self.bytes = waiting;
        self.answered.rotate_right(1);
        let [newest, ..] = &mut self.answered;
        *newest = answered;
        let decayed = self.peak.saturating_sub(self.peak / DECAY_DIVISOR);
        self.peak = self.answered.iter().sum::<usize>().max(decayed);
    }

    pub(crate) fn sent(&mut self, session: PlayerSession, sent: Sent, bytes: usize) {
        self.bytes = self.bytes.saturating_add(bytes);
        self.in_flight.push(InFlight {
            session,
            sent,
            bytes,
            tick: self.now,
        });
    }

    #[must_use]
    pub(crate) fn room(&self) -> usize {
        let grown = self.peak.saturating_add(self.peak / GROWTH_DIVISOR);
        grown.max(MIN_WINDOW_BYTES).saturating_sub(self.bytes)
    }
}
