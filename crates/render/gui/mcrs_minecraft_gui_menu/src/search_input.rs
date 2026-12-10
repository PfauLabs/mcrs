use bevy::input::keyboard::KeyboardInput;
use mcrs_minecraft_client_widget::KeyModifiers;
use mcrs_minecraft_edit_box::Anchor;

#[derive(Clone, Debug)]
pub enum SearchInput {
    Key {
        input: KeyboardInput,
        modifiers: KeyModifiers,
    },
    SelectAll,
    Click(Anchor),
    SelectWord,
    Drag,
}
