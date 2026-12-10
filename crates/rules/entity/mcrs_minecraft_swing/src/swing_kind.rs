use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SwingKind {
    None,
    #[default]
    Whack,
    Stab,
}

impl SwingKind {
    pub(crate) fn read(value: ValueRef<'_>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Word(word))) => match word.id {
                0 => Some(Self::None),
                1 => Some(Self::Whack),
                2 => Some(Self::Stab),
                _ => None,
            },
            _ => None,
        }
    }
}
