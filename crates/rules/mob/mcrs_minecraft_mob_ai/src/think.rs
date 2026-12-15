use crate::{Cadence, MobBrain, Turn};
use mcrs_minecraft_mob_view::Intents;

pub fn think<W: ?Sized, B: MobBrain<W>>(
    brain: &mut B,
    wake: &mut u64,
    cadence: Cadence,
    woken: bool,
    turn: &Turn<'_, W>,
) -> Option<Intents> {
    let tick = turn.tick;
    if woken {
        *wake = (*wake).min(cadence.next_evaluation(tick));
    }
    if *wake > tick {
        return None;
    }
    if !cadence.is_full_evaluation(tick) {
        *wake = cadence.next_evaluation(tick);
        return None;
    }
    let mut intents = Intents::default();
    let next = brain.evaluate(turn, &mut intents);
    *wake = next.max(tick.saturating_add(1));
    Some(intents)
}
