use crate::entity_library::EntityLibrary;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacities {
    pub full_rigs: u32,
    pub bones: u32,
    pub faces: u32,
}

impl Capacities {
    #[must_use]
    pub fn for_cap(library: &EntityLibrary, full_rigs: u32) -> Self {
        let bones = library
            .definitions
            .iter()
            .map(|definition| definition.max_bones)
            .max()
            .unwrap_or(1);
        let lanes = library
            .definitions
            .iter()
            .map(|definition| definition.expand_lanes)
            .max()
            .unwrap_or(1);
        Self {
            full_rigs,
            bones: full_rigs.saturating_mul(bones),
            faces: full_rigs.saturating_mul(lanes).saturating_mul(3),
        }
    }
}
