use mcrs_minecraft_gui_geometry::GuiRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSprite {
    Normal,
    Highlighted,
    Disabled,
}

impl ButtonSprite {
    pub(crate) const fn of(active: bool, highlighted: bool) -> Self {
        match (active, highlighted) {
            (true, false) => Self::Normal,
            (true, true) => Self::Highlighted,
            (false, _) => Self::Disabled,
        }
    }
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetSprite {
    Button(ButtonSprite),
    Image {
        active: bool,
        highlighted: bool,
    },
    Checkbox {
        selected: bool,
        highlighted: bool,
    },
    Slider {
        bar_highlighted: bool,
        handle_highlighted: bool,
        handle_rect: GuiRect,
    },
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetPlacement {
    Screen,
    Area { clip: GuiRect, shift: i32 },
    Hidden,
}
