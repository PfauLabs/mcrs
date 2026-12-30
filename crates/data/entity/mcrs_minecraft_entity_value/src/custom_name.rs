use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[cfg_attr(feature = "bevy", component(immutable))]
pub struct CustomName(pub Option<Text<Named>>);
