use mcrs_minecraft_item_stack::Kind;

pub trait StackView {
    fn kind(&self) -> Kind;

    fn count(&self) -> u32;
}
