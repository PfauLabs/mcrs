use bevy_ecs::component::Component;
use mcrs_minecraft_engine_columns::GenerationAnswer;

#[derive(Component, Debug, Default)]
pub struct ColumnAnswers {
    answers: Vec<GenerationAnswer>,
}

impl ColumnAnswers {
    pub fn push(&mut self, answer: GenerationAnswer) {
        self.answers.push(answer);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.answers.is_empty()
    }

    pub(crate) fn drain_in_column_order(&mut self) -> impl Iterator<Item = GenerationAnswer> + '_ {
        self.answers.sort_by_key(|answer| answer.column);
        self.answers.drain(..)
    }
}

impl Extend<GenerationAnswer> for ColumnAnswers {
    fn extend<T: IntoIterator<Item = GenerationAnswer>>(&mut self, answers: T) {
        self.answers.extend(answers);
    }
}
