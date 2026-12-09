use mcrs_engine_link::{Stage, Step};
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_engine_columns::{GenerationAnswer, GenerationOutcome};
use mcrs_voxel::ColumnPos;

pub(crate) struct FlatStage {
    column: StoredColumn,
    wanted: Vec<ColumnPos>,
}

impl FlatStage {
    pub(crate) fn new(column: StoredColumn) -> Self {
        Self {
            column,
            wanted: Vec::new(),
        }
    }
}

impl Stage for FlatStage {
    const NAME: &'static str = "flat generation";

    type Input = ColumnPos;
    type Output = GenerationAnswer;
    type TaskOutput = ();

    fn receive(&mut self, column: ColumnPos) {
        self.wanted.push(column);
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        for column in self.wanted.drain(..) {
            step.emit(GenerationAnswer {
                column,
                outcome: GenerationOutcome::Generated(Box::new(self.column.clone())),
            });
        }
    }

    fn has_work(&self) -> bool {
        !self.wanted.is_empty()
    }
}
