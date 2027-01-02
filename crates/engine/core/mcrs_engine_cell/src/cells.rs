use std::collections::BTreeSet;

use bevy_ecs::entity::Entity;
use mcrs_engine_link::{Link, StageHost};

use crate::cell_held::CellHeld;
use crate::cell_output::CellOutput;
use crate::cell_stage::{CellStage, Command, Reply};
use crate::cell_world::CellWorld;

pub struct Cells<W: CellWorld> {
    cells: Vec<(Entity, Link<CellStage<W>>)>,
}

impl<W: CellWorld> Default for Cells<W> {
    fn default() -> Self {
        Self { cells: Vec::new() }
    }
}

impl<W: CellWorld> Cells<W> {
    pub fn add<'a>(
        &mut self,
        cell: Entity,
        world: W,
        host: impl Into<StageHost<'a>>,
    ) -> Result<(), CellHeld> {
        if self.cells.iter().any(|(held, _)| *held == cell) {
            return Err(CellHeld { cell });
        }
        self.cells
            .push((cell, Link::new(CellStage::new(world), host)));
        Ok(())
    }

    pub fn remove(&mut self, cell: Entity) -> impl Future<Output = Option<W>> + Send + use<W> {
        let removed = self
            .cells
            .extract_if(.., |(held, _)| *held == cell)
            .map(|(_, link)| link)
            .next();
        async move {
            let mut link = removed?;
            link.send(Command::Stop);
            link.answered().await;
            link.outputs().find_map(|reply| match reply {
                Reply::Stopped(world) => Some(world),
                Reply::Ticked(_) => None,
            })
        }
    }

    pub async fn tick(
        &mut self,
        cells: &BTreeSet<Entity>,
        mut input: impl FnMut(Entity) -> W::Input,
    ) -> Vec<CellOutput<W::Output>> {
        for (cell, link) in &mut self.cells {
            if cells.contains(cell) {
                link.send(Command::Tick(input(*cell)));
            }
        }
        for (cell, link) in &mut self.cells {
            if cells.contains(cell) {
                link.answered().await;
            }
        }
        let mut outputs = Vec::with_capacity(cells.len());
        for (cell, link) in &mut self.cells {
            if !cells.contains(cell) {
                continue;
            }
            for reply in link.outputs() {
                if let Reply::Ticked(output) = reply {
                    outputs.push(CellOutput {
                        cell: *cell,
                        output,
                    });
                }
            }
        }
        outputs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;
    use mcrs_engine_link::Placement;

    use std::sync::mpsc;
    use std::sync::mpsc::{Receiver, Sender};

    use bevy_tasks::block_on;

    struct Gated {
        name: u8,
        signal: Option<Sender<()>>,
        gate: Option<Receiver<()>>,
    }

    impl CellWorld for Gated {
        type Input = u8;
        type Output = u8;

        fn tick(&mut self, input: u8) -> u8 {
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
        let mut cells = Cells::default();
        let mut labels = World::new();
        let first = labels.spawn_empty().id();
        let second = labels.spawn_empty().id();
        cells
            .add(
                first,
                Gated {
                    name: 1,
                    signal: None,
                    gate: Some(gate),
                },
                Placement::Thread,
            )
            .expect("a new label");
        cells
            .add(
                second,
                Gated {
                    name: 2,
                    signal: Some(signal),
                    gate: None,
                },
                Placement::Thread,
            )
            .expect("a new label");

        let input = |cell| if cell == first { 3 } else { 4 };
        let outputs = block_on(cells.tick(&BTreeSet::from([second, first]), input));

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

        fn tick(&mut self, _input: ()) {}
    }

    #[test]
    fn dropping_the_cells_stops_the_threads() {
        let (alive, gone) = mpsc::channel();
        let mut cells = Cells::default();
        let cell = World::new().spawn_empty().id();
        cells
            .add(cell, Alive { _alive: alive }, Placement::Thread)
            .expect("a new label");
        block_on(cells.tick(&BTreeSet::from([cell]), |_| ()));

        drop(cells);

        assert!(gone.recv().is_err(), "the world sent nothing");
    }
}
