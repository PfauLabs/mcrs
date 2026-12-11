use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;

use mcrs_minecraft_swing::SwingAnimation;

use crate::swing_animation_view::SwingAnimationView;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InteractAnimation(pub SwingAnimation);

impl Typed<'_> for InteractAnimation {
    const TYPE: ComponentType = ComponentType(DataComponentType::InteractAnimation.id().number());

    fn read(value: ValueRef<'_>) -> Option<Self> {
        SwingAnimationView::read(value).map(|view| Self(view.0))
    }
}
