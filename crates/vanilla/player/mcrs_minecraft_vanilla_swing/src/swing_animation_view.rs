use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SWING_ANIMATION_DURATION;
use mcrs_minecraft_item_shape::shapes::SWING_ANIMATION_TYPE;
use mcrs_minecraft_swing::SwingAnimation;
use mcrs_minecraft_swing::SwingKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SwingAnimationView(pub(crate) SwingAnimation);

impl SwingAnimationView {
    pub(crate) fn read(value: ValueRef<'_>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let kind = Self::kind(record.field(SWING_ANIMATION_TYPE).ok()?)?;
        let duration = match ValueView::of(record.field(SWING_ANIMATION_DURATION).ok()?) {
            Ok(ValueView::Leaf(Leaf::Int(duration))) => duration,
            _ => return None,
        };
        Some(Self(SwingAnimation { kind, duration }))
    }

    fn kind(value: ValueRef<'_>) -> Option<SwingKind> {
        match ValueView::of(value) {
            Ok(ValueView::Leaf(Leaf::Word(word))) => match word.id {
                0 => Some(SwingKind::None),
                1 => Some(SwingKind::Whack),
                2 => Some(SwingKind::Stab),
                _ => None,
            },
            _ => None,
        }
    }
}
