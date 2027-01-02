use mcrs_minecraft_edit_box::Edit;
use mcrs_minecraft_widget_kernel::KeyModifiers;

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GuiKey {
    Tab,
    Enter,
    Space,
    NumpadEnter,
    Up,
    Down,
    Left,
    Right,
    Backspace,
    Delete,
    Home,
    End,
    Digit(u8),
}

impl GuiKey {
    pub(crate) const fn is_activation(self) -> bool {
        matches!(self, Self::Enter | Self::Space | Self::NumpadEnter)
    }

    pub(crate) const fn is_arrow(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Left | Self::Right)
    }

    #[must_use]
    pub(crate) const fn edit(self, modifiers: KeyModifiers) -> Option<Edit> {
        let step = modifiers.step();
        let anchor = modifiers.anchor();
        match self {
            Self::Backspace => Some(Edit::Backspace(step)),
            Self::Delete => Some(Edit::Delete(step)),
            Self::Left => Some(Edit::Left { step, anchor }),
            Self::Right => Some(Edit::Right { step, anchor }),
            Self::Home => Some(Edit::Home(anchor)),
            Self::End => Some(Edit::End(anchor)),
            _ => None,
        }
    }
}
