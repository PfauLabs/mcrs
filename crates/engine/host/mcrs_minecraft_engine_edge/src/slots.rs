use mcrs_minecraft_engine_session::PlayerSession;
use rustc_hash::FxHashMap;

const FIRST_SLOTS: usize = 1;

const LATE_TICKS: u32 = 2;

const STEP_DIVISOR: usize = 8;

const ANSWER_TICKS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Columns(u32),
    Scenery(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Held,
    Taken,
    Refused,
}

struct Holder {
    probe: Option<u32>,
    sent: Vec<Sent>,
    active: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Growth {
    Doubling,
    Steps { fast_answers: usize },
}

pub(crate) struct Slots {
    holders: FxHashMap<PlayerSession, Holder>,
    limit: usize,
    growth: Growth,
    lowered: u32,
    idle_ticks: u32,
    fast: usize,
    late: usize,
    is_awaited: bool,
    now: u32,
}

impl Default for Slots {
    fn default() -> Self {
        Self {
            holders: FxHashMap::default(),
            limit: FIRST_SLOTS,
            growth: Growth::Doubling,
            lowered: 0,
            idle_ticks: 0,
            fast: 0,
            late: 0,
            is_awaited: false,
            now: 0,
        }
    }
}

impl Slots {
    #[must_use]
    pub(crate) fn now(&self) -> u32 {
        self.now
    }

    pub(crate) fn begin_ticks(&mut self, ticks: u32) {
        self.now = self.now.wrapping_add(ticks);
        self.idle_ticks = if self.holders.is_empty() {
            self.idle_ticks.saturating_add(ticks)
        } else {
            0
        };
        if self.idle_ticks >= ANSWER_TICKS {
            self.growth = Growth::Doubling;
        }
    }

    pub(crate) fn answer_probe(&mut self, session: PlayerSession, tick: u32, fastest: u32) {
        let now = self.now;
        let Some(holder) = self.holders.get_mut(&session) else {
            return;
        };
        if holder.probe != Some(tick) {
            return;
        }
        holder.probe = None;
        holder.active = now;
        if is_since(tick, self.lowered) {
            if is_late(now.wrapping_sub(tick), fastest) {
                self.late = self.late.saturating_add(1);
            } else {
                self.fast = self.fast.saturating_add(1);
            }
        }
    }

    pub(crate) fn settle(
        &mut self,
        is_answered: impl Fn(PlayerSession, Sent) -> bool,
        needs_slot: impl Fn(PlayerSession) -> bool,
        fastest: impl Fn(PlayerSession) -> Option<u32>,
    ) {
        let now = self.now;
        let lowered = self.lowered;
        let mut overdue = 0usize;
        self.holders.retain(|&session, holder| {
            let waiting = holder.sent.len();
            holder.sent.retain(|&sent| !is_answered(session, sent));
            if holder.sent.len() < waiting {
                holder.active = now;
            }
            if let Some(tick) = holder.probe
                && is_since(tick, lowered)
                && fastest(session).is_some_and(|fastest| is_late(now.wrapping_sub(tick), fastest))
            {
                overdue = overdue.saturating_add(1);
            }
            now.wrapping_sub(holder.active) < ANSWER_TICKS
                && (!holder.sent.is_empty() || needs_slot(session))
        });
        self.adjust(overdue);
        self.is_awaited = false;
    }

    fn adjust(&mut self, overdue: usize) {
        let fast = std::mem::take(&mut self.fast);
        let late = std::mem::take(&mut self.late).saturating_add(overdue);
        if late > fast {
            let step = (self.limit / STEP_DIVISOR).max(1);
            self.limit = self.limit.saturating_sub(step).max(FIRST_SLOTS);
            self.lowered = self.now;
            self.growth = Growth::Steps { fast_answers: 0 };
        } else if self.is_awaited {
            let added = match &mut self.growth {
                Growth::Doubling => fast,
                Growth::Steps { fast_answers } => {
                    let answers = fast_answers.saturating_add(fast);
                    *fast_answers = answers % STEP_DIVISOR;
                    answers / STEP_DIVISOR
                }
            };
            self.limit = self.limit.saturating_add(added);
        }
    }

    #[must_use]
    pub(crate) fn take(&mut self, session: PlayerSession) -> Turn {
        if self.holders.contains_key(&session) {
            return Turn::Held;
        }
        if self.holders.len() >= self.limit {
            self.is_awaited = true;
            return Turn::Refused;
        }
        self.holders.insert(
            session,
            Holder {
                probe: Some(self.now),
                sent: Vec::new(),
                active: self.now,
            },
        );
        Turn::Taken
    }

    #[must_use]
    pub(crate) fn take_spare(&mut self, session: PlayerSession) -> Turn {
        if self.is_awaited {
            Turn::Refused
        } else {
            self.take(session)
        }
    }

    pub(crate) fn sent(&mut self, session: PlayerSession, sent: Sent) -> bool {
        let Some(holder) = self.holders.get_mut(&session) else {
            return false;
        };
        holder.sent.push(sent);
        holder.active = self.now;
        true
    }

    pub(crate) fn forget(&mut self, is_gone: impl Fn(PlayerSession) -> bool) {
        self.holders.retain(|&session, _| !is_gone(session));
    }
}

pub(crate) fn is_since(tick: u32, start: u32) -> bool {
    tick.wrapping_sub(start) <= u32::MAX / 2
}

fn is_late(age: u32, fastest: u32) -> bool {
    age >= fastest.saturating_add(LATE_TICKS)
}
