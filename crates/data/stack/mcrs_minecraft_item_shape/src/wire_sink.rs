use mcrs_minecraft_item_component_key::component_type::ComponentType;

use crate::shape::EmptyStack;

#[derive(Clone, Copy)]
pub enum StackSite<'a> {
    Template,
    Wire(EmptyStack),
    Slot(&'a [u8]),
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub at: &'a [u8],
    pub rest: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdForm {
    Plain,
    Holder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Patch {
    Keep(i32),
    Drop(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Kept,
    Removed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Value,
    Entry,
    Refused,
    Removal(ComponentType),
}
