use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_item_stack::ItemStack;

#[derive(Message, Clone, Debug)]
pub struct MenuInput {
    pub viewer: Entity,
    pub action: MenuAction,
}

#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum MenuAction {
    Click(Click),
    Creative(CreativeClick),
    Close,
}

#[derive(Clone, Debug)]
pub struct CreativeClick {
    pub area: CreativeArea,
    pub click: Click,
}

#[derive(Clone, Debug)]
pub enum CreativeArea {
    Grid(Option<ItemStack>),
    Hotbar,
    Inventory,
    Destroy,
}
