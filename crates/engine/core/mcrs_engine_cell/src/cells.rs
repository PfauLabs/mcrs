use std::collections::{BTreeMap, BTreeSet};

use mcrs_engine_link::{Link, StageHost};

use crate::cell_id::CellId;
use crate::cell_output::CellOutput;
use crate::cell_stage::{CellStage, Command, Reply};
use crate::cell_world::CellWorld;
use crate::lent::Lent;
use crate::tick::Tick;
use crate::tick_error::TickError;

pub struct Cells<W: CellWorld> {
    cells: BTreeMap<CellId, Cell<W>>,
    next_id: u64,
}

struct Cell<W: CellWorld> {
    link: Link<CellStage<W>>,
    whereabouts: Whereabouts,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Whereabouts {
    Home,
    Lent,
}

impl<W: CellWorld> Default for Cells<W> {
    fn default() -> Self {
        Self::new()
    }
}

impl<W: CellWorld> Cells<W> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
            next_id: 0,
        }
    }

    pub fn add<'a>(&mut self, world: W, host: impl Into<StageHost<'a>>) -> CellId {
        let cell = CellId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        let link = Link::new(CellStage::new(world), host);
        self.cells.insert(
            cell,
            Cell {
                link,
                whereabouts: Whereabouts::Home,
            },
        );
        cell
    }

    pub fn remove(&mut self, cell: CellId) -> impl Future<Output = Option<W>> + Send + use<W> {
        let removed = self
            .cells
            .remove(&cell)
            .filter(|entry| entry.whereabouts == Whereabouts::Home);
        async move {
            let mut entry = removed?;
            entry.link.send(Command::Stop);
            entry.link.answered().await;
            entry.link.outputs().find_map(|reply| match reply {
                Reply::Stopped(world) => Some(world),
                Reply::Ticked(_) | Reply::Lent(_) => None,
            })
        }
    }

    pub async fn tick(
        &mut self,
        tick: Tick,
        cells: &BTreeSet<CellId>,
        mut input: impl FnMut(CellId) -> W::Input,
    ) -> Result<Vec<CellOutput<W::Output>>, TickError> {
        let lent = cells.iter().find(|cell| {
            self.cells
                .get(cell)
                .is_some_and(|entry| entry.whereabouts == Whereabouts::Lent)
        });
        if let Some(&cell) = lent {
            return Err(TickError::Lent { cell });
        }
        for &cell in cells {
            if let Some(entry) = self.cells.get_mut(&cell) {
                entry.link.send(Command::Tick {
                    tick,
                    input: input(cell),
                });
            }
        }
        for cell in cells {
            if let Some(entry) = self.cells.get_mut(cell) {
                entry.link.answered().await;
            }
        }
        let mut outputs = Vec::with_capacity(cells.len());
        for &cell in cells {
            let Some(entry) = self.cells.get_mut(&cell) else {
                continue;
            };
            for reply in entry.link.outputs() {
                if let Reply::Ticked(output) = reply {
                    outputs.push(CellOutput { cell, output });
                }
            }
        }
        Ok(outputs)
    }

    pub async fn lend(&mut self, cell: CellId) -> Option<Lent<W>> {
        let entry = self.cells.get_mut(&cell)?;
        if entry.whereabouts == Whereabouts::Lent {
            return None;
        }
        entry.link.send(Command::Lend);
        entry.link.answered().await;
        let world = entry.link.outputs().find_map(|reply| match reply {
            Reply::Lent(world) => Some(world),
            Reply::Ticked(_) | Reply::Stopped(_) => None,
        })?;
        entry.whereabouts = Whereabouts::Lent;
        Some(Lent { cell, world })
    }

    pub fn give_back(&mut self, lent: Lent<W>) {
        let Some(entry) = self.cells.get_mut(&lent.cell) else {
            return;
        };
        entry.link.send(Command::Return(lent.world));
        entry.whereabouts = Whereabouts::Home;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_engine_link::Placement;

    use std::sync::mpsc;
    use std::sync::mpsc::{Receiver, Sender};

    use bevy_tasks::block_on;

    struct Sum {
        total: u64,
    }

    impl CellWorld for Sum {
        type Input = u64;
        type Output = u64;

        fn tick(&mut self, tick: Tick, input: u64) -> u64 {
            self.total += tick.0 + input;
            self.total
        }
    }

    #[test]
    fn a_lent_world_keeps_what_the_borrower_changed() {
        for placement in [Placement::Inline, Placement::Thread] {
            let mut cells = Cells::new();
            let cell = cells.add(Sum { total: 0 }, placement);
            let mut lent = block_on(cells.lend(cell)).expect("the world is home");
            assert_eq!(
                block_on(cells.tick(Tick(1), &BTreeSet::from([cell]), |_| 0)),
                Err(TickError::Lent { cell })
            );
            lent.world_mut().total = 40;
            cells.give_back(lent);

            let outputs = block_on(cells.tick(Tick(1), &BTreeSet::from([cell]), |_| 1))
                .expect("the world is back");

            assert_eq!(outputs, [CellOutput { cell, output: 42 }]);
        }
    }

    struct Gated {
        name: u8,
        signal: Option<Sender<()>>,
        gate: Option<Receiver<()>>,
    }

    impl CellWorld for Gated {
        type Input = u8;
        type Output = u8;

        fn tick(&mut self, _tick: Tick, input: u8) -> u8 {
            if let Some(signal) = &self.signal {
                signal.send(()).expect("the waiting world is alive");
            }
            if let Some(gate) = &self.gate {
                gate.recv().expect("the signalling world is alive");
            }
            self.name * 10 + input
        }
    }

    #[test]
    fn outputs_keep_cell_order_whatever_world_finishes_first() {
        let (signal, gate) = mpsc::channel();
        let mut cells = Cells::new();
        let first = cells.add(
            Gated {
                name: 1,
                signal: None,
                gate: Some(gate),
            },
            Placement::Thread,
        );
        let second = cells.add(
            Gated {
                name: 2,
                signal: Some(signal),
                gate: None,
            },
            Placement::Thread,
        );

        let input = |cell| if cell == first { 3 } else { 4 };
        let outputs = block_on(cells.tick(Tick(0), &BTreeSet::from([second, first]), input))
            .expect("no world is lent");

        assert_eq!(
            outputs,
            [
                CellOutput {
                    cell: first,
                    output: 13
                },
                CellOutput {
                    cell: second,
                    output: 24
                },
            ]
        );
    }

    struct Alive {
        _alive: Sender<()>,
    }

    impl CellWorld for Alive {
        type Input = ();
        type Output = ();

        fn tick(&mut self, _tick: Tick, _input: ()) {}
    }

    #[test]
    fn dropping_the_cells_stops_the_threads() {
        let (alive, gone) = mpsc::channel();
        let mut cells = Cells::new();
        let cell = cells.add(Alive { _alive: alive }, Placement::Thread);
        block_on(cells.tick(Tick(0), &BTreeSet::from([cell]), |_| ())).expect("no world is lent");

        drop(cells);

        assert!(gone.recv().is_err(), "the world sent nothing");
    }
}
