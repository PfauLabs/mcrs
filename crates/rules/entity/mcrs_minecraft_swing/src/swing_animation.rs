#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SwingAnimation {
    pub kind: SwingKind,
    pub duration: i32,
}

impl Default for SwingAnimation {
    fn default() -> Self {
        Self {
            kind: SwingKind::Whack,
            duration: 6,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SwingKind {
    None,
    #[default]
    Whack,
    Stab,
}
