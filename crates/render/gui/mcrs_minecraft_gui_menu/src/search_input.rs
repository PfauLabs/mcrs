use bevy::input::keyboard::KeyboardInput;
use mcrs_minecraft_edit_box::Anchor;
use mcrs_minecraft_widget_kernel::KeyModifiers;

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
