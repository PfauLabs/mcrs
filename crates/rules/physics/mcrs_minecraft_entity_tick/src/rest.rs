use mcrs_minecraft_motion_state::Body;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Rest {
    #[default]
    Awake,
    Candidate(Body),
    Resting(Body),
}

#[must_use]
pub fn same_bits(a: &Body, b: &Body) -> bool {
    let bits = |body: &Body| {
        [body.position, body.velocity, body.stuck].map(|vector| vector.to_array().map(f64::to_bits))
    };
    bits(a) == bits(b)
        && a.fall_distance.to_bits() == b.fall_distance.to_bits()
        && a.flags == b.flags
        && a.support == b.support
        && a.support_missed == b.support_missed
        && a.in_water == b.in_water
        && a.in_lava == b.in_lava
        && a.eyes_in_water == b.eyes_in_water
        && a.eyes_in_lava == b.eyes_in_lava
        && a.water_height.to_bits() == b.water_height.to_bits()
        && a.lava_height.to_bits() == b.lava_height.to_bits()
}
