use bevy::window::{CursorGrabMode, CursorOptions};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorGrab {
    Free,
    Grabbed,
}

pub fn grab(cursor: &mut CursorOptions, state: CursorGrab) {
    let grabbed = state == CursorGrab::Grabbed;
    cursor.grab_mode = if grabbed {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
    cursor.visible = !grabbed;
}
