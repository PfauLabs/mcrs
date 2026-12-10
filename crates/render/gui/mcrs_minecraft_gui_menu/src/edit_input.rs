use bevy::clipboard::{Clipboard, ClipboardRead};
use bevy::prelude::KeyCode;

use mcrs_minecraft_chat_client::{Key, TabDirection};
use mcrs_minecraft_client_widget::KeyModifiers;
use mcrs_minecraft_edit_box::Edit;

pub fn screen_key(code: KeyCode, modifiers: KeyModifiers) -> Option<Key> {
    let (step, anchor) = (modifiers.step(), modifiers.anchor());
    Some(match code {
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        KeyCode::Tab => Key::Tab {
            direction: if modifiers.shift {
                TabDirection::Backward
            } else {
                TabDirection::Forward
            },
        },
        KeyCode::Escape => Key::Escape,
        KeyCode::Enter | KeyCode::NumpadEnter => Key::Enter,
        KeyCode::Backspace => Key::Edit(Edit::Backspace(step)),
        KeyCode::Delete => Key::Edit(Edit::Delete(step)),
        KeyCode::ArrowLeft => Key::Edit(Edit::Left { step, anchor }),
        KeyCode::ArrowRight => Key::Edit(Edit::Right { step, anchor }),
        KeyCode::Home => Key::Edit(Edit::Home(anchor)),
        KeyCode::End => Key::Edit(Edit::End(anchor)),
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::KeyA if modifiers.is_shortcut() => Key::Edit(Edit::SelectAll),
        KeyCode::KeyC if modifiers.is_shortcut() => Key::Copy,
        KeyCode::KeyX if modifiers.is_shortcut() => Key::Edit(Edit::Cut),
        _ => return None,
    })
}

pub fn pastes(code: KeyCode, modifiers: KeyModifiers) -> bool {
    modifiers.is_shortcut() && code == KeyCode::KeyV
}

pub fn clipboard_text(clipboard: Option<&mut Clipboard>) -> Option<String> {
    match clipboard?.fetch_text() {
        ClipboardRead::Ready(Ok(text)) => Some(text),
        _ => None,
    }
}

pub fn copy_text(clipboard: Option<&mut Clipboard>, text: &str) {
    if let Some(clipboard) = clipboard {
        let _ = clipboard.set_text(text);
    }
}
