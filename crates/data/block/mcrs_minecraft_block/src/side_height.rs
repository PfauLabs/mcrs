use crate::block_schema::PropertyValue;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SideHeight {
    #[default]
    None = 0,
    Low = 1,
    Tall = 2,
}

impl SideHeight {
    const ALL: [SideHeight; 3] = [SideHeight::None, SideHeight::Low, SideHeight::Tall];

    #[must_use]
    pub const fn digit(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub fn from_digit(digit: usize) -> Option<SideHeight> {
        Self::ALL.get(digit).copied()
    }

    const fn name(self) -> &'static str {
        match self {
            SideHeight::None => "none",
            SideHeight::Low => "low",
            SideHeight::Tall => "tall",
        }
    }

    #[must_use]
    pub(crate) fn property_value(self) -> PropertyValue {
        PropertyValue::Str(self.name().into())
    }

    #[must_use]
    pub(crate) fn from_property_value(value: &PropertyValue) -> Option<SideHeight> {
        Self::ALL
            .into_iter()
            .find(|side| value.renders_to(side.name()))
    }
}
