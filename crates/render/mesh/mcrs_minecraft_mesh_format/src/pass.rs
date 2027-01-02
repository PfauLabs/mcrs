#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub enum Pass {
    #[default]
    Solid = 0,
    Cutout = 1,
    Translucent = 2,
}

impl Pass {
    pub const COUNT: usize = 3;

    pub const ALL: [Pass; Pass::COUNT] = [Pass::Solid, Pass::Cutout, Pass::Translucent];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Pass::Solid => "solid",
            Pass::Cutout => "cutout",
            Pass::Translucent => "translucent",
        }
    }

    #[must_use]
    pub(crate) const fn translucent(self) -> bool {
        matches!(self, Pass::Translucent)
    }

    #[must_use]
    pub(crate) const fn writes_depth(self) -> bool {
        !self.translucent()
    }

    pub fn of_mut<T>(self, table: &mut [T; Pass::COUNT]) -> &mut T {
        let [solid, cutout, translucent] = table;
        match self {
            Pass::Solid => solid,
            Pass::Cutout => cutout,
            Pass::Translucent => translucent,
        }
    }

    #[must_use]
    pub(crate) const fn from_index(index: usize) -> Option<Pass> {
        match index {
            0 => Some(Pass::Solid),
            1 => Some(Pass::Cutout),
            2 => Some(Pass::Translucent),
            _ => None,
        }
    }
}
