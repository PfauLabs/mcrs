use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyLabel {
    Literal(&'static str),
    Translation(&'static str),
}

#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindKey {
    Unbound = 0,
    KeyA = 1,
    KeyB = 2,
    KeyC = 3,
    KeyD = 4,
    KeyE = 5,
    KeyF = 6,
    KeyG = 7,
    KeyH = 8,
    KeyI = 9,
    KeyJ = 10,
    KeyK = 11,
    KeyL = 12,
    KeyM = 13,
    KeyN = 14,
    KeyO = 15,
    KeyP = 16,
    KeyQ = 17,
    KeyR = 18,
    KeyS = 19,
    KeyT = 20,
    KeyU = 21,
    KeyV = 22,
    KeyW = 23,
    KeyX = 24,
    KeyY = 25,
    KeyZ = 26,
    Digit0 = 30,
    Digit1 = 31,
    Digit2 = 32,
    Digit3 = 33,
    Digit4 = 34,
    Digit5 = 35,
    Digit6 = 36,
    Digit7 = 37,
    Digit8 = 38,
    Digit9 = 39,
    F1 = 51,
    F2 = 52,
    F3 = 53,
    F4 = 54,
    F5 = 55,
    F6 = 56,
    F7 = 57,
    F8 = 58,
    F9 = 59,
    F10 = 60,
    F11 = 61,
    F12 = 62,
    Space = 70,
    Tab = 71,
    Enter = 72,
    Backspace = 73,
    Delete = 74,
    Insert = 75,
    Home = 76,
    End = 77,
    PageUp = 78,
    PageDown = 79,
    CapsLock = 80,
    ArrowUp = 81,
    ArrowDown = 82,
    ArrowLeft = 83,
    ArrowRight = 84,
    ShiftLeft = 90,
    ShiftRight = 91,
    ControlLeft = 92,
    ControlRight = 93,
    AltLeft = 94,
    AltRight = 95,
    Minus = 100,
    Equal = 101,
    BracketLeft = 102,
    BracketRight = 103,
    Backslash = 104,
    Semicolon = 105,
    Quote = 106,
    Backquote = 107,
    Comma = 108,
    Period = 109,
    Slash = 110,
    Numpad0 = 120,
    Numpad1 = 121,
    Numpad2 = 122,
    Numpad3 = 123,
    Numpad4 = 124,
    Numpad5 = 125,
    Numpad6 = 126,
    Numpad7 = 127,
    Numpad8 = 128,
    Numpad9 = 129,
    NumpadEnter = 130,
}

impl BindKey {
    #[must_use]
    pub const fn code(self) -> u16 {
        self as u16
    }

    #[must_use]
    pub const fn label(self) -> KeyLabel {
        if let Some(letter) = self.alphanumeric_label() {
            return KeyLabel::Literal(letter);
        }
        KeyLabel::Translation(self.translation_key())
    }

    const fn alphanumeric_label(self) -> Option<&'static str> {
        Some(match self {
            Self::KeyA => "A",
            Self::KeyB => "B",
            Self::KeyC => "C",
            Self::KeyD => "D",
            Self::KeyE => "E",
            Self::KeyF => "F",
            Self::KeyG => "G",
            Self::KeyH => "H",
            Self::KeyI => "I",
            Self::KeyJ => "J",
            Self::KeyK => "K",
            Self::KeyL => "L",
            Self::KeyM => "M",
            Self::KeyN => "N",
            Self::KeyO => "O",
            Self::KeyP => "P",
            Self::KeyQ => "Q",
            Self::KeyR => "R",
            Self::KeyS => "S",
            Self::KeyT => "T",
            Self::KeyU => "U",
            Self::KeyV => "V",
            Self::KeyW => "W",
            Self::KeyX => "X",
            Self::KeyY => "Y",
            Self::KeyZ => "Z",
            Self::Digit0 => "0",
            Self::Digit1 => "1",
            Self::Digit2 => "2",
            Self::Digit3 => "3",
            Self::Digit4 => "4",
            Self::Digit5 => "5",
            Self::Digit6 => "6",
            Self::Digit7 => "7",
            Self::Digit8 => "8",
            Self::Digit9 => "9",
            _ => return None,
        })
    }

    const fn translation_key(self) -> &'static str {
        match self {
            Self::F1 => "key.keyboard.f1",
            Self::F2 => "key.keyboard.f2",
            Self::F3 => "key.keyboard.f3",
            Self::F4 => "key.keyboard.f4",
            Self::F5 => "key.keyboard.f5",
            Self::F6 => "key.keyboard.f6",
            Self::F7 => "key.keyboard.f7",
            Self::F8 => "key.keyboard.f8",
            Self::F9 => "key.keyboard.f9",
            Self::F10 => "key.keyboard.f10",
            Self::F11 => "key.keyboard.f11",
            Self::F12 => "key.keyboard.f12",
            Self::Space => "key.keyboard.space",
            Self::Tab => "key.keyboard.tab",
            Self::Enter => "key.keyboard.enter",
            Self::Backspace => "key.keyboard.backspace",
            Self::Delete => "key.keyboard.delete",
            Self::Insert => "key.keyboard.insert",
            Self::Home => "key.keyboard.home",
            Self::End => "key.keyboard.end",
            Self::PageUp => "key.keyboard.page.up",
            Self::PageDown => "key.keyboard.page.down",
            Self::CapsLock => "key.keyboard.caps.lock",
            Self::ArrowUp => "key.keyboard.up",
            Self::ArrowDown => "key.keyboard.down",
            Self::ArrowLeft => "key.keyboard.left",
            Self::ArrowRight => "key.keyboard.right",
            Self::ShiftLeft => "key.keyboard.left.shift",
            Self::ShiftRight => "key.keyboard.right.shift",
            Self::ControlLeft => "key.keyboard.left.control",
            Self::ControlRight => "key.keyboard.right.control",
            Self::AltLeft => "key.keyboard.left.alt",
            Self::AltRight => "key.keyboard.right.alt",
            Self::Minus => "key.keyboard.minus",
            Self::Equal => "key.keyboard.equal",
            Self::BracketLeft => "key.keyboard.left.bracket",
            Self::BracketRight => "key.keyboard.right.bracket",
            Self::Backslash => "key.keyboard.backslash",
            Self::Semicolon => "key.keyboard.semicolon",
            Self::Quote => "key.keyboard.apostrophe",
            Self::Backquote => "key.keyboard.grave.accent",
            Self::Comma => "key.keyboard.comma",
            Self::Period => "key.keyboard.period",
            Self::Slash => "key.keyboard.slash",
            Self::Numpad0 => "key.keyboard.keypad.0",
            Self::Numpad1 => "key.keyboard.keypad.1",
            Self::Numpad2 => "key.keyboard.keypad.2",
            Self::Numpad3 => "key.keyboard.keypad.3",
            Self::Numpad4 => "key.keyboard.keypad.4",
            Self::Numpad5 => "key.keyboard.keypad.5",
            Self::Numpad6 => "key.keyboard.keypad.6",
            Self::Numpad7 => "key.keyboard.keypad.7",
            Self::Numpad8 => "key.keyboard.keypad.8",
            Self::Numpad9 => "key.keyboard.keypad.9",
            Self::NumpadEnter => "key.keyboard.keypad.enter",
            _ => "key.keyboard.unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyBindAction {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Sneak,
    Sprint,
    Inventory,
    Drop,
    SwapHands,
    Chat,
    TogglePerspective,
    Screenshot,
    ToggleHud,
}

impl KeyBindAction {
    pub const ALL: [Self; 14] = [
        Self::Forward,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Jump,
        Self::Sneak,
        Self::Sprint,
        Self::Inventory,
        Self::Drop,
        Self::SwapHands,
        Self::Chat,
        Self::TogglePerspective,
        Self::Screenshot,
        Self::ToggleHud,
    ];

    #[must_use]
    pub const fn default_key(self) -> BindKey {
        match self {
            Self::Forward => BindKey::KeyW,
            Self::Back => BindKey::KeyS,
            Self::Left => BindKey::KeyA,
            Self::Right => BindKey::KeyD,
            Self::Jump => BindKey::Space,
            Self::Sneak => BindKey::ShiftLeft,
            Self::Sprint => BindKey::ControlLeft,
            Self::Inventory => BindKey::KeyE,
            Self::Drop => BindKey::KeyQ,
            Self::SwapHands => BindKey::KeyF,
            Self::Chat => BindKey::KeyT,
            Self::TogglePerspective => BindKey::F5,
            Self::Screenshot => BindKey::F2,
            Self::ToggleHud => BindKey::F1,
        }
    }

    #[must_use]
    pub const fn translation_key(self) -> &'static str {
        match self {
            Self::Forward => "key.forward",
            Self::Back => "key.back",
            Self::Left => "key.left",
            Self::Right => "key.right",
            Self::Jump => "key.jump",
            Self::Sneak => "key.sneak",
            Self::Sprint => "key.sprint",
            Self::Inventory => "key.inventory",
            Self::Drop => "key.drop",
            Self::SwapHands => "key.swapOffhand",
            Self::Chat => "key.chat",
            Self::TogglePerspective => "key.togglePerspective",
            Self::Screenshot => "key.screenshot",
            Self::ToggleHud => "key.toggleGui",
        }
    }

    #[must_use]
    pub const fn category_key(self) -> &'static str {
        match self {
            Self::Forward
            | Self::Back
            | Self::Left
            | Self::Right
            | Self::Jump
            | Self::Sneak
            | Self::Sprint => "key.categories.movement",
            Self::Inventory | Self::Drop | Self::SwapHands => "key.categories.inventory",
            Self::Chat => "key.categories.multiplayer",
            Self::TogglePerspective | Self::Screenshot | Self::ToggleHud => "key.categories.misc",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeyBinds {
    pub forward: BindKey,
    pub back: BindKey,
    pub left: BindKey,
    pub right: BindKey,
    pub jump: BindKey,
    pub sneak: BindKey,
    pub sprint: BindKey,
    pub inventory: BindKey,
    pub chat: BindKey,
    pub drop: BindKey,
    pub swap_hands: BindKey,
    pub toggle_perspective: BindKey,
    pub screenshot: BindKey,
    pub toggle_hud: BindKey,
}

impl Default for KeyBinds {
    fn default() -> Self {
        Self {
            forward: KeyBindAction::Forward.default_key(),
            back: KeyBindAction::Back.default_key(),
            left: KeyBindAction::Left.default_key(),
            right: KeyBindAction::Right.default_key(),
            jump: KeyBindAction::Jump.default_key(),
            sneak: KeyBindAction::Sneak.default_key(),
            sprint: KeyBindAction::Sprint.default_key(),
            inventory: KeyBindAction::Inventory.default_key(),
            chat: KeyBindAction::Chat.default_key(),
            drop: KeyBindAction::Drop.default_key(),
            swap_hands: KeyBindAction::SwapHands.default_key(),
            toggle_perspective: KeyBindAction::TogglePerspective.default_key(),
            screenshot: KeyBindAction::Screenshot.default_key(),
            toggle_hud: KeyBindAction::ToggleHud.default_key(),
        }
    }
}

impl KeyBinds {
    #[must_use]
    pub const fn get(self, action: KeyBindAction) -> BindKey {
        match action {
            KeyBindAction::Forward => self.forward,
            KeyBindAction::Back => self.back,
            KeyBindAction::Left => self.left,
            KeyBindAction::Right => self.right,
            KeyBindAction::Jump => self.jump,
            KeyBindAction::Sneak => self.sneak,
            KeyBindAction::Sprint => self.sprint,
            KeyBindAction::Inventory => self.inventory,
            KeyBindAction::Chat => self.chat,
            KeyBindAction::Drop => self.drop,
            KeyBindAction::SwapHands => self.swap_hands,
            KeyBindAction::TogglePerspective => self.toggle_perspective,
            KeyBindAction::Screenshot => self.screenshot,
            KeyBindAction::ToggleHud => self.toggle_hud,
        }
    }

    pub fn set(&mut self, action: KeyBindAction, key: BindKey) {
        match action {
            KeyBindAction::Forward => self.forward = key,
            KeyBindAction::Back => self.back = key,
            KeyBindAction::Left => self.left = key,
            KeyBindAction::Right => self.right = key,
            KeyBindAction::Jump => self.jump = key,
            KeyBindAction::Sneak => self.sneak = key,
            KeyBindAction::Sprint => self.sprint = key,
            KeyBindAction::Inventory => self.inventory = key,
            KeyBindAction::Chat => self.chat = key,
            KeyBindAction::Drop => self.drop = key,
            KeyBindAction::SwapHands => self.swap_hands = key,
            KeyBindAction::TogglePerspective => self.toggle_perspective = key,
            KeyBindAction::Screenshot => self.screenshot = key,
            KeyBindAction::ToggleHud => self.toggle_hud = key,
        }
    }
}
