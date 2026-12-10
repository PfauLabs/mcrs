use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SWING_ANIMATION_DURATION;
use mcrs_minecraft_item_shape::shapes::SWING_ANIMATION_TYPE;

use crate::SwingKind;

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

impl SwingAnimation {
    pub(crate) fn read(value: ValueRef<'_>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let kind = SwingKind::read(record.field(SWING_ANIMATION_TYPE).ok()?)?;
        let duration = match ValueView::of(record.field(SWING_ANIMATION_DURATION).ok()?) {
            Ok(ValueView::Leaf(Leaf::Int(duration))) => duration,
            _ => return None,
        };
        Some(Self { kind, duration })
    }
}
