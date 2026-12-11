use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EquippableSlot {
    Mainhand,
    Feet,
    Legs,
    Chest,
    Head,
    Offhand,
    Body,
    Saddle,
}

impl EquippableSlot {
    pub(crate) fn read(value: ValueRef<'_>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Word(word))) => match word.id {
                0 => Some(Self::Mainhand),
                1 => Some(Self::Feet),
                2 => Some(Self::Legs),
                3 => Some(Self::Chest),
                4 => Some(Self::Head),
                5 => Some(Self::Offhand),
                6 => Some(Self::Body),
                7 => Some(Self::Saddle),
                _ => None,
            },
            _ => None,
        }
    }
}
