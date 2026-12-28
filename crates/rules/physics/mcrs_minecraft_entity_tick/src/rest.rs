use mcrs_minecraft_motion_state::BodyState;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RestState {
    #[default]
    Awake,
    Candidate(BodyState),
    Resting(BodyState),
}

impl RestState {
    #[must_use]
    pub fn same_bits(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Awake, Self::Awake) => true,
            (Self::Candidate(before), Self::Candidate(after))
            | (Self::Resting(before), Self::Resting(after)) => same_bits(before, after),
            _ => false,
        }
    }
}

#[must_use]
pub fn same_bits(a: &BodyState, b: &BodyState) -> bool {
    let bits = |body: &BodyState| {
        [body.position, body.velocity, body.stuck].map(|vector| vector.to_array().map(f64::to_bits))
    };
    bits(a) == bits(b)
        && a.fall_distance.to_bits() == b.fall_distance.to_bits()
        && a.flags == b.flags
        && a.support == b.support
        && a.support_missed == b.support_missed
        && a.fluid.same_bits(&b.fluid)
}
