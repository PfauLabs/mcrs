use mcrs_minecraft_item_component_key::component_type::ComponentType;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HashedComponent {
    pub component: ComponentType,
    pub hash: i32,
}
