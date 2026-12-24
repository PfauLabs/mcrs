use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_container_click::EntryPress;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryPressed {
    pub viewer: Entity,
    pub menu: Entity,
    pub entry: u16,
    pub press: EntryPress,
}
