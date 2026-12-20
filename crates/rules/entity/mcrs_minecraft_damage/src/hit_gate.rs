use crate::DamageTags;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct HitGate {
    pub immune: DamageTags,
    pub invulnerable: bool,
    pub ability_invulnerable: bool,
}

impl HitGate {
    #[must_use]
    pub const fn new(immune: DamageTags) -> Self {
        Self {
            immune,
            invulnerable: false,
            ability_invulnerable: false,
        }
    }
}
