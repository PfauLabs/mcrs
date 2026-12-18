use bevy::prelude::KeyCode;
use mcrs_minecraft_container_click::Gesture;

pub const DROP: KeyCode = KeyCode::KeyQ;
pub const SWAP_OFFHAND: KeyCode = KeyCode::KeyF;
pub const SHIFT: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
pub const CONTROL: [KeyCode; 2] = [KeyCode::ControlLeft, KeyCode::ControlRight];
pub const HOTBAR: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

pub fn key_gesture_with(
    key: KeyCode,
    drop: Option<KeyCode>,
    swap_hands: Option<KeyCode>,
) -> Option<Gesture> {
    if swap_hands == Some(key) {
        return Some(Gesture::OffhandKey);
    }
    if drop == Some(key) {
        return Some(Gesture::DropKey);
    }
    let index = HOTBAR.iter().position(|&hotbar| hotbar == key)?;
    let number = u8::try_from(index).ok()?.checked_add(1)?;
    Some(Gesture::HotbarKey(number))
}

pub fn key_gesture(key: KeyCode) -> Option<Gesture> {
    key_gesture_with(key, Some(DROP), Some(SWAP_OFFHAND))
}
