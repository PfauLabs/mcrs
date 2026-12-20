use crate::block_schema::PropertyValue;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SideHeight {
    #[default]
    None = 0,
    Low = 1,
    Tall = 2,
}

impl SideHeight {
    const fn name(self) -> &'static str {
        match self {
            SideHeight::None => "none",
            SideHeight::Low => "low",
            SideHeight::Tall => "tall",
        }
    }

    #[must_use]
    pub fn property_value(self) -> PropertyValue {
        PropertyValue::Str(self.name().into())
    }

    #[must_use]
    pub fn from_property_value(value: &PropertyValue) -> Option<SideHeight> {
        [SideHeight::None, SideHeight::Low, SideHeight::Tall]
            .into_iter()
            .find(|side| value.renders_to(side.name()))
    }
}
