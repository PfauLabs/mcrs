use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct BossBarName(pub Text<Named>);
