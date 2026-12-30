use mcrs_minecraft_engine_session::PlayerSession;

const WINDOW_TICKS: usize = 5;

const MIN_WINDOW_BYTES: usize = 128 * 1024 * 1024;

const GROWTH_DIVISOR: usize = 8;

const DECAY_DIVISOR: usize = 32;

const ANSWER_TICKS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Columns(u32),
    Scenery,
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
    #[must_use]
    pub(crate) fn now(&self) -> u32 {
        self.now
    }

    pub(crate) fn forget(&mut self, is_gone: impl Fn(PlayerSession) -> bool) {
        self.in_flight.retain(|batch| !is_gone(batch.session));
    }

    pub(crate) fn begin_ticks(
        &mut self,
        ticks: u32,
        is_answered: impl Fn(PlayerSession, Sent, u32) -> bool,
    ) {
        self.now = self.now.wrapping_add(ticks);
        let now = self.now;
        let mut answered = 0usize;
        let mut waiting = 0usize;
        self.in_flight.retain(|batch| {
            if is_answered(batch.session, batch.sent, batch.tick) {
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
        for _ in 0..ticks {
            self.answered.rotate_right(1);
            let [newest, ..] = &mut self.answered;
            *newest = answered / ticks as usize;
            let decayed = self.peak.saturating_sub(self.peak / DECAY_DIVISOR);
            self.peak = self.answered.iter().sum::<usize>().max(decayed);
        }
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
