const OUTSIDE: i16 = -999;
const NOWHERE: i16 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Clicked {
    Entry(u16),
    Outside,
    Nowhere,
}

impl From<i16> for Clicked {
    fn from(index: i16) -> Self {
        match u16::try_from(index) {
            Ok(entry) => Self::Entry(entry),
            Err(_) if index == OUTSIDE => Self::Outside,
            Err(_) => Self::Nowhere,
        }
    }
}

impl Clicked {
    #[must_use]
    pub fn index(self) -> Option<i16> {
        match self {
            Self::Entry(entry) => i16::try_from(entry).ok(),
            Self::Outside => Some(OUTSIDE),
            Self::Nowhere => Some(NOWHERE),
        }
    }
}
