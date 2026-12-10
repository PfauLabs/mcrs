use core::time::Duration;
use mcrs_minecraft_gui_menu::gui_key;

use mcrs_minecraft_client_widget::DOUBLE_CLICK_MS;

use mcrs_minecraft_client_widget::GuiKey;
use mcrs_minecraft_container_gesture::Modifiers;
use mcrs_minecraft_edit_box::Anchor;
use mcrs_minecraft_menu_geometry::CreativeHit;

use crate::creative_grid::CreativeGrid;
use mcrs_minecraft_gui_container::gesture_input::GestureInput;
use mcrs_minecraft_gui_container::hover::Hover;
use mcrs_minecraft_gui_container::item_key_codes;
use mcrs_minecraft_gui_menu::SearchInput;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ScrollDrag {
    #[default]
    Idle,
    Dragging,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SearchPress {
    #[default]
    None,
    Held(Duration),
    Released(Duration),
}

impl SearchPress {
    fn at(self) -> Option<Duration> {
        match self {
            Self::None => None,
            Self::Held(at) | Self::Released(at) => Some(at),
        }
    }
}

pub(crate) fn search_press(
    search: &mut SearchPress,
    at: Duration,
    modifiers: Modifiers,
) -> SearchInput {
    let double = search
        .at()
        .is_some_and(|last| at.saturating_sub(last) <= Duration::from_millis(DOUBLE_CLICK_MS));
    *search = SearchPress::Held(at);
    if double {
        SearchInput::SelectWord
    } else if modifiers.shift {
        SearchInput::Click(Anchor::Keep)
    } else {
        SearchInput::Click(Anchor::Move)
    }
}

pub(crate) fn swaps_from_search(
    frame: &mut GestureInput<CreativeGrid>,
    input: &SearchInput,
    hover: Hover,
    modifiers: Modifiers,
) -> bool {
    let SearchInput::Key { input, .. } = input else {
        return false;
    };
    if !matches!(gui_key(input.key_code), Some(GuiKey::Digit(_))) {
        return false;
    }
    let Some(gesture) = item_key_codes::key_gesture(input.key_code) else {
        return false;
    };
    if let Hover::Creative(CreativeHit::GridSlot(slot)) = hover
        && frame.grid.and_then(|grid| grid.stack(slot)).is_none()
    {
        return false;
    }
    frame.click(hover, gesture, modifiers)
}
