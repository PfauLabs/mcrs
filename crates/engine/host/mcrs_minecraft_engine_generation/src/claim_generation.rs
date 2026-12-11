use core::error::Error;
use core::fmt;

use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_engine_cells::GenerationClaim;

use crate::column_answers::ColumnAnswers;
use crate::column_requests::ColumnRequests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeneratorClaimed;

impl fmt::Display for GeneratorClaimed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a generator already claims this dimension")
    }
}

impl Error for GeneratorClaimed {}

pub fn claim_generation(label: &mut EntityWorldMut<'_>) -> Result<(), GeneratorClaimed> {
    if label.contains::<GenerationClaim>() {
        return Err(GeneratorClaimed);
    }
    label.insert((
        GenerationClaim,
        ColumnRequests::default(),
        ColumnAnswers::default(),
    ));
    Ok(())
}
