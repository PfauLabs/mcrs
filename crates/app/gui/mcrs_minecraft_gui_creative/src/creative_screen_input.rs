use crate::creative_grid::CreativeGrid;
use crate::creative_screen_state::CreativeScreenState;
use crate::creative_search_edit;
use crate::creative_tab_content::CreativeTabContent;
use bevy::clipboard::Clipboard;
use bevy::ecs::system::SystemParam;
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::time::Real;
use core::time::Duration;
use mcrs_minecraft_client_widget::DOUBLE_CLICK_MS;
use mcrs_minecraft_client_widget::GuiKey;
use mcrs_minecraft_container_gesture::Modifiers;
use mcrs_minecraft_edit_box::Anchor;
use mcrs_minecraft_font::Font;
use mcrs_minecraft_gui_container::gesture_input::GestureInput;
use mcrs_minecraft_gui_container::hover::Hover;

use crate::creative_grid::creative_part;
use crate::creative_search_edit::SearchInput;
use mcrs_minecraft_creative_geometry::CreativeHit;
use mcrs_minecraft_creative_geometry::{CreativeTab, CreativeTabKind};
use mcrs_minecraft_gui_container::item_key_codes;
use mcrs_minecraft_gui_menu::gui_key;
use mcrs_minecraft_gui_menu::{clipboard_text, copy_text, text_width};
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::gui_clock;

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
    hover: Hover<CreativeHit>,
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
    if let Some(CreativeHit::GridSlot(slot)) = creative_part(hover)
        && frame.grid.and_then(|grid| grid.stack(slot)).is_none()
    {
        return false;
    }
    frame.click(hover, gesture, modifiers)
}

#[derive(SystemParam)]
pub(crate) struct CreativeScreenEdit<'w> {
    screen: Option<ResMut<'w, CreativeScreenState>>,
    content: Option<Res<'w, CreativeTabContent>>,
    clipboard: Option<ResMut<'w, Clipboard>>,
    font: Option<Res<'w, Font>>,
    time: Option<Res<'w, Time<Real>>>,
}

impl CreativeScreenEdit<'_> {
    pub(crate) fn select(&mut self, tab: CreativeTab) {
        let now_ms = self.time.as_deref().map(gui_clock);
        self.with(|screen, content| {
            screen.select(tab, content);
            if let Some(now_ms) = now_ms
                && screen.selected().kind() == CreativeTabKind::Search
            {
                screen.focus_search(now_ms);
            }
        });
    }

    pub(crate) fn wheel(&mut self, vertical: f64) {
        self.with(|screen, _| screen.wheel(vertical));
    }

    pub(crate) fn prev_page(&mut self) {
        self.with(CreativeScreenState::prev_page);
    }

    pub(crate) fn next_page(&mut self) {
        self.with(CreativeScreenState::next_page);
    }

    pub(crate) fn drag_scroll(&mut self, at: CreativePointer) {
        self.with(|screen, content| {
            let top = screen.geometry(at.size, content).window().y;
            screen.drag_scroll(top, at.mouse.y);
        });
    }

    fn with(&mut self, change: impl FnOnce(&mut CreativeScreenState, &CreativeTabContent)) {
        if let (Some(screen), Some(content)) = (self.screen.as_mut(), self.content.as_deref()) {
            change(screen, content);
        }
    }

    pub(crate) fn edit_search(&mut self, input: &SearchInput, at: CreativePointer) {
        let (Some(screen), Some(content)) = (self.screen.as_mut(), self.content.as_deref()) else {
            return;
        };
        let mut clipboard = self.clipboard.as_deref_mut();
        let width = text_width(self.font.as_deref());
        let search_box = screen.geometry(at.size, content).search_box();
        let mut copied = None;
        screen.edit_search(content, |edit| {
            copied = creative_search_edit::apply_search(
                edit,
                input,
                search_box,
                at.mouse.x,
                &width,
                || clipboard_text(clipboard.as_deref_mut()),
            );
        });
        if let Some(text) = copied {
            copy_text(clipboard, &text);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CreativePointer {
    pub(crate) size: GuiSize,
    pub(crate) mouse: DVec2,
}
