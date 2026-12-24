use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_tab_list::{Audience, KeptPlayer, PlayerRow, SkinId};

use crate::session::Session;
use crate::spec::{Spec, Spot, SpotRows, Watcher, look, player, row};

const PLAYERS: u32 = 60;

struct Author {
    random: XoroshiroRandom,
    next: u64,
}

impl Author {
    fn below(&mut self, bound: usize) -> usize {
        self.random.next_u32_bound(bound as u32) as usize
    }

    fn id(&mut self) -> u64 {
        u64::from(self.random.next_u32_bound(PLAYERS))
    }

    fn fresh(&mut self) -> u64 {
        self.next += 1;
        1000 + self.next
    }

    fn row(&mut self) -> PlayerRow {
        let mut row = row(self.id(), self.below(5) as i32 - 2);
        self.dress(&mut row);
        row
    }

    fn dress(&mut self, row: &mut PlayerRow) {
        match self.below(6) {
            0 => row.hidden = !row.hidden,
            1 => row.look.game_mode = GameMode::ALL[self.below(4)],
            2 => row.look.latency = self.below(500) as i32,
            3 => row.look.name = look(self.fresh()).name,
            4 => row.look.skin = Some(SkinId(self.below(3) as u64)),
            _ => row.order = self.below(9) as i32 - 4,
        }
    }

    fn spot(&mut self) -> Spot {
        let id = self.fresh();
        let mut spot = Spot::text(id);
        if self.below(2) == 0 {
            let count = [3, 10, 50][self.below(3)];
            let mut rows: Vec<_> = (0..count).map(|_| self.row()).collect();
            settle(&mut rows);
            spot.rows = SpotRows::Players(rows);
        }
        if self.below(4) == 0 {
            spot.audience = Audience::Only(player(self.id() % 4));
        }
        spot
    }

    fn spec(&mut self) -> Spec {
        let columns = self.below(5);
        if columns == 0 {
            return Spec::Run((0..3).map(|_| self.spot()).collect());
        }
        let mut spots = |_| (0..self.below(4)).map(|_| self.spot()).collect();
        Spec::Columns((0..columns).map(&mut spots).collect())
    }

    fn edit(&mut self, spec: &mut Spec) {
        if self.below(40) == 0 {
            *spec = self.spec();
        }
        let columns = spec.columns_mut();
        let from = self.below(columns.len());
        let to = self.below(columns.len());
        if columns[from].is_empty() || self.below(8) == 0 {
            let at = self.below(columns[from].len() + 1);
            let spot = self.spot();
            columns[from].splice(at..at, [spot]);
            return;
        }
        let at = self.below(columns[from].len());
        match self.below(8) {
            0 => drop(columns[from].drain(at..=at)),
            1 => {
                let spot: Vec<_> = columns[from].drain(at..=at).collect();
                let at = self.below(columns[to].len() + 1);
                columns[to].splice(at..at, spot);
            }
            _ => match &mut columns[from][at].rows {
                SpotRows::Text(text) => *text = look(self.fresh()),
                SpotRows::Players(rows) => {
                    let row = self.below(rows.len().max(1));
                    match self.below(3) {
                        0 => rows.push(self.row()),
                        1 if row < rows.len() => drop(rows.drain(row..=row)),
                        _ => rows
                            .iter_mut()
                            .skip(row)
                            .take(1)
                            .for_each(|r| self.dress(r)),
                    }
                    settle(rows);
                }
            },
        }
    }

    fn watch(&mut self, watcher: &mut Watcher) {
        let ids = |author: &mut Self| {
            let count = author.below(5);
            (0..count).map(|_| player(author.id())).collect::<Vec<_>>()
        };
        watcher.sees = ids(self);
        let kept = ids(self).into_iter().map(|player| KeptPlayer {
            player,
            look: look(player.as_u128() as u64),
        });
        watcher.kept = kept.collect();
    }
}

fn settle(rows: &mut Vec<PlayerRow>) {
    let mut seen = std::collections::HashSet::new();
    rows.retain(|row| seen.insert(row.player));
    rows.sort_by_key(|row| -row.order);
}

fn play(seed: u64, steps: usize) {
    let mut author = Author {
        random: XoroshiroRandom::new(seed),
        next: 0,
    };
    let mut specs = [author.spec(), author.spec()];
    let mut lists = specs
        .each_ref()
        .map(|spec| Session::new(spec, (0..3).map(Watcher::new).collect()));
    for _ in 0..steps {
        for (spec, list) in specs.iter_mut().zip(&mut lists) {
            for _ in 0..author.below(4) {
                author.edit(spec);
            }
            if author.below(3) == 0 {
                let watcher = author.below(list.watchers.len().max(1));
                let watching = list.watchers.iter_mut().skip(watcher).take(1);
                watching.for_each(|watching| author.watch(&mut watching.watcher));
            }
            list.compute(spec);
        }
        let mut movers = Vec::new();
        if author.below(4) == 0 {
            let [first, second] = &mut lists;
            movers = vec![first.leave(&second.table), second.leave(&first.table)];
        }
        for (list, spec) in lists.iter_mut().zip(&specs) {
            list.finish(spec);
        }
        for (mover, to) in movers.into_iter().zip([1, 0]) {
            lists[to].watchers.extend(mover);
        }
        for (list, spec) in lists.iter_mut().zip(&specs) {
            list.step(spec);
        }
    }
}

#[test]
fn a_client_always_holds_the_wanted_rows() {
    for seed in 0..8 {
        play(seed, 60);
    }
}

mod exhaustive {
    use super::play;

    #[test]
    fn a_client_always_holds_the_wanted_rows() {
        for seed in 100..200 {
            play(seed, 300);
        }
    }
}
