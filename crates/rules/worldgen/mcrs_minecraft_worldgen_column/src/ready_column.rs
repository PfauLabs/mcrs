use mcrs_minecraft_anvil::StoredColumn;

use crate::column_draft::DraftError;
use crate::plan_inputs::UnknownName;

#[derive(Clone, Debug)]
pub struct ReadyColumn(pub(crate) StoredColumn);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReadyColumnError {
    #[error(transparent)]
    Biome(#[from] UnknownName),
    #[error(transparent)]
    Draft(#[from] DraftError),
}
