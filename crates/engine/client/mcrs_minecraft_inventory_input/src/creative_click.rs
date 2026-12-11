use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_item_stack::ItemStack;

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
