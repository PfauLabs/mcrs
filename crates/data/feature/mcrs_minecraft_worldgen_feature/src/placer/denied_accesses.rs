use mcrs_minecraft_volume::Denied;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessKind {
    Read,
    Write,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FarBiomeError {
    #[error("no biome of the table matches the climate, {substitute} stands in")]
    NoClimateMatch { substitute: u16 },
}

impl FarBiomeError {
    pub fn substitute(self) -> u16 {
        match self {
            Self::NoClimateMatch { substitute } => substitute,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error(transparent)]
    Volume(#[from] Denied),
    #[error(transparent)]
    FarBiome(#[from] FarBiomeError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeniedAccess {
    pub at: BlockPos,
    pub kind: AccessKind,
    pub why: Refusal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeniedAccesses {
    count: u32,
    first: Option<DeniedAccess>,
}

impl DeniedAccesses {
    pub fn record(&mut self, at: BlockPos, kind: AccessKind, why: impl Into<Refusal>) {
        self.count = self.count.saturating_add(1);
        self.first.get_or_insert(DeniedAccess {
            at,
            kind,
            why: why.into(),
        });
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn first(&self) -> Option<DeniedAccess> {
        self.first
    }
}
