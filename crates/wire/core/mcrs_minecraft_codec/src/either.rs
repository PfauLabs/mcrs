use mcrs_minecraft_data_value::data_value;
use serde::{Deserialize, Serialize};

#[data_value]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Either<L, R> {
    Left(L),
    Right(R),
}
