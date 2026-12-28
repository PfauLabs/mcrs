const SNEAKING: f64 = 0.8;

const INVISIBLE: f64 = 0.7;

const LEAST_COVER: f32 = 0.1;

const ARMOR_SLOTS: f32 = 4.0;

const LEAST_VISIBLE_REACH: f64 = 2.0;

pub const FULLY_VISIBLE: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Concealment {
    pub sneaking: bool,
    pub invisible_armor: Option<u8>,
}

#[must_use]
pub fn visibility_factor(concealment: Concealment) -> f32 {
    let mut factor = 1.0;
    if concealment.sneaking {
        factor *= SNEAKING;
    }
    if let Some(armor) = concealment.invisible_armor {
        let cover = (f32::from(armor) / ARMOR_SLOTS).max(LEAST_COVER);
        factor *= INVISIBLE * f64::from(cover);
    }
    factor.clamp(0.0, 10.0) as f32
}

#[must_use]
pub fn visible_reach(range: f64, visibility: f32) -> f64 {
    (range * f64::from(visibility)).max(LEAST_VISIBLE_REACH)
}
