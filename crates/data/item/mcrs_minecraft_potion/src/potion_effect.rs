use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PotionEffect {
    pub effect: MobEffect,
    pub amplifier: u8,
    pub duration: i32,
    pub ambient: bool,
    pub show_particles: bool,
    pub show_icon: bool,
}

impl PotionEffect {
    #[must_use]
    pub(crate) const fn new(effect: MobEffect, amplifier: u8, duration: i32) -> Self {
        Self {
            effect,
            amplifier,
            duration,
            ambient: false,
            show_particles: true,
            show_icon: true,
        }
    }
}
