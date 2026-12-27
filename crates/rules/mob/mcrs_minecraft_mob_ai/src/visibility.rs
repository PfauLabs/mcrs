#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Concealment {
    pub sneaking: bool,
    pub invisible_armor: Option<u8>,
}

#[must_use]
pub fn visibility_factor(concealment: Concealment) -> f32 {
    let _ = concealment;
    1.0
}
