use crate::placement::Placement;
use crate::stage_pool::StagePool;

#[derive(Clone, Copy, Debug)]
pub enum StageHost<'a> {
    Placed(Placement),
    Pool(&'a StagePool),
}

impl From<Placement> for StageHost<'_> {
    fn from(placement: Placement) -> Self {
        Self::Placed(placement)
    }
}

impl<'a> From<&'a StagePool> for StageHost<'a> {
    fn from(pool: &'a StagePool) -> Self {
        Self::Pool(pool)
    }
}
