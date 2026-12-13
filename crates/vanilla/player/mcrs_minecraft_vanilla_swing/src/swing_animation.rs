use mcrs_minecraft_item_component_key::{
    component_type::ComponentType, data_component_type_keys::DataComponentType,
};
use mcrs_minecraft_item_shape::{
    Leaf, Typed, ValueRef, ValueView, shapes::SWING_ANIMATION_DURATION,
    shapes::SWING_ANIMATION_TYPE,
};
use mcrs_minecraft_swing::{SwingAnimation, SwingKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AttackAnimation(pub SwingAnimation);

impl Typed<'_> for AttackAnimation {
    const TYPE: ComponentType = ComponentType(DataComponentType::AttackAnimation.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        read_swing_animation(value).map(Self)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InteractAnimation(pub SwingAnimation);

impl Typed<'_> for InteractAnimation {
    const TYPE: ComponentType = ComponentType(DataComponentType::InteractAnimation.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        read_swing_animation(value).map(Self)
    }
}

fn read_swing_animation(value: ValueRef<'_>) -> Option<SwingAnimation> {
    let Ok(ValueView::Record(record)) = ValueView::of(value) else {
        return None;
    };
    let kind = read_kind(record.field(SWING_ANIMATION_TYPE).ok()?)?;
    let duration = match ValueView::of(record.field(SWING_ANIMATION_DURATION).ok()?) {
        Ok(ValueView::Leaf(Leaf::Int(duration))) => duration,
        _ => return None,
    };
    Some(SwingAnimation { kind, duration })
}

fn read_kind(value: ValueRef<'_>) -> Option<SwingKind> {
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
