use mcrs_minecraft_widget_kernel::KeyModifiers;

pub(crate) const SHIFT: KeyModifiers = {
    let mut modifiers = KeyModifiers::NONE;
    modifiers.shift = true;
    modifiers
};

pub(crate) const CONTROL: KeyModifiers = {
    let mut modifiers = KeyModifiers::NONE;
    modifiers.control = true;
    modifiers
};
