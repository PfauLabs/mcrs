use bevy::input::keyboard::KeyboardInput;
use mcrs_minecraft_chat_client::Key;
use mcrs_minecraft_edit_box::{Anchor, Edit, EditBox};
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_gui_menu::{pastes, screen_key};
use mcrs_minecraft_widget_kernel::KeyModifiers;

#[derive(Clone, Debug)]
pub(crate) enum SearchInput {
    Key {
        input: KeyboardInput,
        modifiers: KeyModifiers,
    },
    SelectAll,
    Click(Anchor),
    SelectWord,
    Drag,
}

pub(crate) fn apply_search(
    edit: &mut EditBox,
    input: &SearchInput,
    search_box: GuiRect,
    mouse_x: f64,
    width: &impl Fn(&str) -> i32,
    paste: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let copied = match input {
        SearchInput::Key { input, modifiers } => type_key(edit, input, *modifiers, paste),
        SearchInput::SelectAll => {
            edit.apply(Edit::SelectAll);
            None
        }
        SearchInput::Click(anchor) => {
            edit.click(search_box, mouse_x, *anchor, width);
            None
        }
        SearchInput::SelectWord => {
            edit.select_word(search_box, mouse_x, width);
            None
        }
        SearchInput::Drag => {
            edit.drag(search_box, mouse_x, width);
            None
        }
    };
    edit.scroll(search_box, width);
    copied
}

fn type_key(
    edit: &mut EditBox,
    input: &KeyboardInput,
    modifiers: KeyModifiers,
    paste: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let Some(key) = screen_key(input.key_code, modifiers) else {
        if pastes(input.key_code, modifiers) {
            if let Some(text) = paste() {
                edit.insert(&text);
            }
        } else if let Some(text) = input.text.as_deref().filter(|_| !modifiers.control) {
            edit.insert(text);
        }
        return None;
    };
    match key {
        Key::Copy => return selected_text(edit),
        Key::Edit(Edit::Cut) => {
            let selected = selected_text(edit);
            edit.apply(Edit::Cut);
            return selected;
        }
        Key::Edit(command) => {
            edit.apply(command);
        }
        Key::Up
        | Key::Down
        | Key::Tab { .. }
        | Key::Escape
        | Key::Enter
        | Key::PageUp
        | Key::PageDown => {}
    }
    None
}

fn selected_text(edit: &EditBox) -> Option<String> {
    let selected = edit.selected();
    (!selected.is_empty()).then(|| selected.to_owned())
}

#[cfg(test)]
mod tests {
    use super::SearchInput;
    use bevy::input::ButtonState;
    use bevy::input::keyboard::Key;
    use bevy::input::keyboard::KeyboardInput;
    use bevy::input::keyboard::NativeKey;
    use bevy::prelude::*;
    use mcrs_minecraft_creative_geometry::CreativeGeometry;
    use mcrs_minecraft_creative_geometry::CreativeTab;
    use mcrs_minecraft_creative_geometry::VisibleTabs;
    use mcrs_minecraft_edit_box::{EditBoxFrame, EditBoxPart};
    use mcrs_minecraft_font::Span;
    use mcrs_minecraft_gui_geometry::GuiRect;
    use mcrs_minecraft_widget_kernel::KeyModifiers;

    use super::apply_search;
    use crate::creative_screen_state::CreativeScreenState;
    use crate::creative_tab_content::CreativeTabContent;

    const SEARCH: CreativeTab = match CreativeTab::new(6) {
        Some(tab) => tab,
        None => panic!("the creative tabs hold the index"),
    };

    fn search_box() -> GuiRect {
        CreativeGeometry::new(195, 136, SEARCH, VisibleTabs::always()).search_box()
    }

    fn opened(content: &CreativeTabContent) -> CreativeScreenState {
        let mut state = CreativeScreenState::default();
        state.content_changed(content);
        state.open(content);
        state
    }

    struct SearchKeyRow {
        name: &'static str,
        keys: &'static [SearchKey],
        text: &'static str,
        scrolled: bool,
        copied: Option<&'static str>,
    }

    #[derive(Clone, Copy)]
    struct SearchKey {
        code: KeyCode,
        text: Option<&'static str>,
        modifiers: KeyModifiers,
    }

    const fn typed(code: KeyCode, text: &'static str) -> SearchKey {
        SearchKey {
            code,
            text: Some(text),
            modifiers: KeyModifiers::NONE,
        }
    }

    const CONTROL: KeyModifiers = {
        let mut modifiers = KeyModifiers::NONE;
        modifiers.control = true;
        modifiers
    };

    const fn shortcut(code: KeyCode) -> SearchKey {
        SearchKey {
            code,
            text: None,
            modifiers: CONTROL,
        }
    }

    const W: SearchKey = typed(KeyCode::KeyW, "w");
    const SELECT_ALL: SearchKey = shortcut(KeyCode::KeyA);
    const COPY: SearchKey = shortcut(KeyCode::KeyC);
    const CUT: SearchKey = shortcut(KeyCode::KeyX);

    #[test]
    fn a_search_key_keeps_the_caret_in_view_and_copies_only_a_selection() {
        let content = CreativeTabContent::default();
        let rows = [
            SearchKeyRow {
                name: "twenty wide characters",
                keys: &[W; 20],
                text: "wwwwwwwwwwwwwwwwwwww",
                scrolled: true,
                copied: None,
            },
            SearchKeyRow {
                name: "a short text",
                keys: &[W; 2],
                text: "ww",
                scrolled: false,
                copied: None,
            },
            SearchKeyRow {
                name: "a copy without a selection",
                keys: &[W, COPY],
                text: "w",
                scrolled: false,
                copied: None,
            },
            SearchKeyRow {
                name: "a cut without a selection",
                keys: &[W, CUT],
                text: "w",
                scrolled: false,
                copied: None,
            },
            SearchKeyRow {
                name: "a cut of the whole text",
                keys: &[W, W, SELECT_ALL, CUT],
                text: "",
                scrolled: false,
                copied: Some("ww"),
            },
        ];
        let width = |text: &str| 6 * i32::try_from(text.chars().count()).unwrap();
        for row in rows {
            let mut state = opened(&content);
            state.select(SEARCH, &content);
            let mut copied = None;
            for key in row.keys {
                let input = SearchInput::Key {
                    input: KeyboardInput {
                        key_code: key.code,
                        logical_key: Key::Unidentified(NativeKey::Unidentified),
                        state: ButtonState::Pressed,
                        text: key.text.map(Into::into),
                        repeat: false,
                        window: Entity::PLACEHOLDER,
                    },
                    modifiers: key.modifiers,
                };
                state.edit_search(&content, |edit| {
                    copied = apply_search(edit, &input, search_box(), 0.0, &width, || None)
                        .or(copied.take());
                });
            }
            assert_eq!(
                state.search_text(),
                row.text,
                "{}: the search text",
                row.name
            );
            assert_eq!(
                copied.as_deref(),
                row.copied,
                "{}: the copied text",
                row.name
            );
            let mut parts: Vec<EditBoxPart<'_, &[Span]>> = Vec::new();
            state.draw_search(EditBoxFrame::new(search_box(), 0), &width, &mut |part| {
                parts.push(part);
            });
            let shown = parts
                .iter()
                .find_map(|part| match part {
                    EditBoxPart::Text { text, .. } => Some(*text),
                    _ => None,
                })
                .unwrap_or_default();
            assert_eq!(
                shown.len() < row.text.len(),
                row.scrolled,
                "{}: the shown text {shown:?}",
                row.name
            );
        }
    }

    #[test]
    fn the_search_caret_blinks_from_the_time_that_the_search_got_the_focus() {
        let content = CreativeTabContent::default();
        let mut state = opened(&content);
        state.select(SEARCH, &content);
        state.focus_search(450);
        let width = |text: &str| 6 * i32::try_from(text.chars().count()).unwrap();
        let shows = |now_ms: u64| {
            let mut parts: Vec<EditBoxPart<'_, &[Span]>> = Vec::new();
            state.draw_search(
                EditBoxFrame::new(search_box(), now_ms),
                &width,
                &mut |part| parts.push(part),
            );
            parts.iter().any(|part| {
                matches!(
                    part,
                    EditBoxPart::CaretBar { .. } | EditBoxPart::CaretUnderscore { .. }
                )
            })
        };
        assert!(shows(450), "on at the focus time");
        assert!(shows(749), "on for 300 ms");
        assert!(!shows(750), "off for the next 300 ms");
    }
}
