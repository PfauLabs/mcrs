use crate::tab_direction::TabDirection;
use mcrs_minecraft_edit_box::Edit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Tab { direction: TabDirection },
    Escape,
    Enter,
    PageUp,
    PageDown,
    Copy,
    Edit(Edit),
}
