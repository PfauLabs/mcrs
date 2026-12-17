use crate::{Cadence, MobAi, PlayerRow, PlayerTable, Turn};
use alloc::vec::Vec;
use mcrs_minecraft_mob_view::{Intents, MobView};
use mcrs_minecraft_random::WorldSeed;

#[derive(Debug)]
pub struct AiPass<'a, W: ?Sized> {
    pub tick: u64,
    pub seed: WorldSeed,
    pub max_lag: u8,
    pub players: &'a PlayerTable,
    pub world: &'a W,
}

pub fn think<W: ?Sized, A: MobAi<W>>(
    ai: &mut A,
    wake: &mut u64,
    cadence: Cadence,
    woken: bool,
    view: &MobView,
    pass: &AiPass<'_, W>,
    players: &mut Vec<PlayerRow>,
) -> Option<Intents> {
    let tick = pass.tick;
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
    players.clear();
    pass.players
        .collect_near(view.position, ai.rules().player_range, players);
    let turn = Turn {
        tick,
        seed: pass.seed,
        max_lag: pass.max_lag,
        cadence,
        view,
        players,
        world: pass.world,
    };
    let mut intents = Intents::default();
    let next = ai.evaluate(&turn, &mut intents);
    *wake = next.max(tick.saturating_add(1));
    Some(intents)
}
