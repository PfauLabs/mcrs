use std::time::{Duration, Instant};

use bevy_ecs::entity::Entity;
use bevy_ecs::event::Event;
use glam::DVec3;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity_key::EntityUuid;

const MATCHED_TICKS_AT_END: u32 = 20;
const QUIET_AFTER_END: Duration = Duration::from_secs(60);

#[derive(Event, Clone, Copy, Debug, PartialEq)]
pub struct MovementMismatch {
    pub player: Entity,
    pub session: PlayerSession,
    pub uuid: EntityUuid,
    pub phase: RunPhase,
    pub suppressed: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunPhase {
    Started(Mismatch),
    Ended(RunSummary),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Offset,
    Hover,
    OnGround,
    HorizontalCollision,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mismatch {
    pub check: Check,
    pub offset: f64,
    pub position: DVec3,
    pub ticks_since_change: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunSummary {
    pub largest: Mismatch,
    pub mismatches: u32,
    pub checked: u32,
    pub skipped: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Judgement {
    Skipped,
    Matched,
    Mismatched(Mismatch),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Line {
    pub(crate) phase: RunPhase,
    pub(crate) suppressed: u32,
}

#[derive(Clone, Copy, Debug)]
struct OpenRun {
    summary: RunSummary,
    matched: u32,
    shown: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MismatchRun {
    open: Option<OpenRun>,
    quiet_until: Option<Instant>,
    suppressed: u32,
}

impl MismatchRun {
    pub(crate) fn judge(&mut self, judgement: Judgement, now: Instant) -> Option<Line> {
        match (judgement, self.open.as_mut()) {
            (Judgement::Mismatched(mismatch), None) => self.start(mismatch, now),
            (Judgement::Mismatched(mismatch), Some(run)) => {
                let summary = &mut run.summary;
                summary.checked = summary.checked.saturating_add(1);
                summary.mismatches = summary.mismatches.saturating_add(1);
                if mismatch.offset > summary.largest.offset {
                    summary.largest = mismatch;
                }
                run.matched = 0;
                self.suppressed = self.suppressed.saturating_add(1);
                None
            }
            (Judgement::Skipped, Some(run)) => {
                run.summary.skipped = run.summary.skipped.saturating_add(1);
                None
            }
            (Judgement::Matched, Some(run)) => {
                run.summary.checked = run.summary.checked.saturating_add(1);
                run.matched = run.matched.saturating_add(1);
                if run.matched < MATCHED_TICKS_AT_END {
                    return None;
                }
                self.end(now)
            }
            (Judgement::Skipped | Judgement::Matched, None) => None,
        }
    }

    pub(crate) fn end(&mut self, now: Instant) -> Option<Line> {
        let run = self.open.take().filter(|run| run.shown)?;
        self.quiet_until = now.checked_add(QUIET_AFTER_END);
        Some(self.line(RunPhase::Ended(run.summary)))
    }

    fn start(&mut self, mismatch: Mismatch, now: Instant) -> Option<Line> {
        let shown = self.quiet_until.is_none_or(|until| now >= until);
        self.open = Some(OpenRun {
            summary: RunSummary {
                largest: mismatch,
                mismatches: 1,
                checked: 1,
                skipped: 0,
            },
            matched: 0,
            shown,
        });
        if shown {
            return Some(self.line(RunPhase::Started(mismatch)));
        }
        self.suppressed = self.suppressed.saturating_add(1);
        None
    }

    fn line(&mut self, phase: RunPhase) -> Line {
        Line {
            phase,
            suppressed: std::mem::take(&mut self.suppressed),
        }
    }
}
