use bevy_ecs::observer::On;
use tracing::info;

use crate::mismatch_run::{MovementMismatch, RunPhase};

pub(crate) fn log_mismatch(event: On<MovementMismatch>) {
    let &MovementMismatch {
        session,
        uuid,
        phase,
        suppressed,
        ..
    } = event.event();
    match phase {
        RunPhase::Started(mismatch) => info!(
            session = session.0,
            uuid = %uuid.0,
            check = ?mismatch.check,
            offset = mismatch.offset,
            position = %mismatch.position,
            ticks_since_change = mismatch.ticks_since_change,
            suppressed,
            "the movement of a player differs from its prediction"
        ),
        RunPhase::Ended(run) => info!(
            session = session.0,
            uuid = %uuid.0,
            check = ?run.largest.check,
            offset = run.largest.offset,
            position = %run.largest.position,
            mismatches = run.mismatches,
            checked = run.checked,
            skipped = run.skipped,
            suppressed,
            "the movement of a player matches its prediction again, or the player left"
        ),
    }
}
