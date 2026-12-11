use crate::Kind;

pub trait StackView {
    fn kind(&self) -> Kind;

    fn count(&self) -> u32;
}
