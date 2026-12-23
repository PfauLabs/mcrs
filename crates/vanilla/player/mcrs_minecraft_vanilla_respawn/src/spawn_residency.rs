#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpawnResidency {
    #[default]
    OnDemand,
    Resident,
}
