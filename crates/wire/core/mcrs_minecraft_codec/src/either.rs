use mcrs_minecraft_dispatch::buffered;
use serde::Serialize;

#[buffered(untagged)]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Either<L, R> {
    Left(L),
    Right(R),
}
