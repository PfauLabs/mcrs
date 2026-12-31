use alloc::borrow::Cow;
use alloc::format;
use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::{CompoundRef, NbtCompound, NbtTag, TagRef};
use mcrs_minecraft_protocol_translation_core::Direction;
use mcrs_minecraft_protocol_translation_rules::KeySubstitute;
use mcrs_minecraft_text::field_name::{
    ACTION, CLICK_EVENT, COMPONENTS, HOVER_EVENT, ID, NAME, SHOW_ENTITY, SHOW_ITEM, SHOW_TEXT,
    TYPE, UUID, VALUE,
};
use mcrs_minecraft_text::{is_allowed_chat_character, is_web_uri};

use crate::data::KEY_RENAMES;

pub(crate) const OLDER_HOVER_EVENT: &str = "hoverEvent";
const OLDER_CLICK_EVENT: &str = "clickEvent";
const CONTENTS: &str = "contents";
const COUNT: &str = "count";
const OPEN_URL: &str = "open_url";
const RUN_COMMAND: &str = "run_command";
const SUGGEST_COMMAND: &str = "suggest_command";
const CHANGE_PAGE: &str = "change_page";
const COPY_TO_CLIPBOARD: &str = "copy_to_clipboard";
const URL: &str = "url";
const COMMAND: &str = "command";
const PAGE: &str = "page";
const FIRST_PAGE: i32 = 1;

struct Names {
    from: &'static str,
    to: &'static str,
}

pub(crate) fn events(hop: Direction, text: &mut NbtCompound) -> u64 {
    match hop {
        Direction::Down => events_down(text),
        Direction::Up => events_up(text),
    }
}

fn events_down(text: &mut NbtCompound) -> u64 {
    let click = Names {
        from: CLICK_EVENT,
        to: OLDER_CLICK_EVENT,
    };
    let hover = Names {
        from: HOVER_EVENT,
        to: OLDER_HOVER_EVENT,
    };
    rename(text, &click, click_down).saturating_add(rename(text, &hover, hover_down))
}

fn events_up(text: &mut NbtCompound) -> u64 {
    let click = Names {
        from: OLDER_CLICK_EVENT,
        to: CLICK_EVENT,
    };
    let hover = Names {
        from: OLDER_HOVER_EVENT,
        to: HOVER_EVENT,
    };
    rename(text, &click, click_up).saturating_add(rename(text, &hover, hover_up))
}

fn rename(
    text: &mut NbtCompound,
    names: &Names,
    form: fn(&mut NbtCompound) -> Option<NbtCompound>,
) -> u64 {
    let mut lost = 0u64;
    text.retain(|name, event| {
        if name != names.from {
            return true;
        }
        let form = match event {
            NbtTag::Compound(event) => form(event),
            _ => None,
        };
        let Some(form) = form else {
            lost = lost.saturating_add(1);
            return false;
        };
        *event = NbtTag::Compound(form);
        true
    });
    text.rename_keys(|name, _| (name == names.from).then(|| names.to.into()));
    lost
}

fn action(event: CompoundRef<'_>) -> Option<String> {
    event.get_str(ACTION).map(Cow::into_owned)
}

fn event(action: String, field: &str, value: impl Into<NbtTag>) -> NbtCompound {
    let mut event = NbtCompound::new();
    event.insert(ACTION, action);
    event.insert(field, value);
    event
}

fn click_down(click: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(click.view())?;
    let text = |field| click.get_str(field).map(Cow::into_owned);
    let value = match action.as_str() {
        OPEN_URL => text(URL)?,
        RUN_COMMAND => {
            let command = text(COMMAND)?;
            if command.starts_with('/') {
                command
            } else {
                format!("/{command}")
            }
        }
        SUGGEST_COMMAND => text(COMMAND)?,
        CHANGE_PAGE => page(click.get(PAGE)?)?,
        COPY_TO_CLIPBOARD => text(VALUE)?,
        _ => return None,
    };
    Some(event(action, VALUE, NbtTag::from(value)))
}

fn page(tag: TagRef<'_>) -> Option<String> {
    Some(match tag {
        TagRef::Byte(page) => page.to_string(),
        TagRef::Short(page) => page.to_string(),
        TagRef::Int(page) => page.to_string(),
        TagRef::Long(page) => page.to_string(),
        _ => return None,
    })
}

fn click_up(click: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(click.view())?;
    let value = click.get_str(VALUE)?.into_owned();
    let field = match action.as_str() {
        OPEN_URL if is_web_uri(&value) => URL,
        RUN_COMMAND | SUGGEST_COMMAND if value.chars().all(is_allowed_chat_character) => COMMAND,
        CHANGE_PAGE => {
            let page = value.parse().ok().filter(|page| *page >= FIRST_PAGE);
            return Some(event(action, PAGE, NbtTag::Int(page.unwrap_or(FIRST_PAGE))));
        }
        COPY_TO_CLIPBOARD => VALUE,
        _ => return None,
    };
    Some(event(action, field, NbtTag::from(value)))
}

fn hover_down(hover: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(hover.view())?;
    let contents = match action.as_str() {
        SHOW_TEXT => hover.remove(VALUE)?,
        SHOW_ITEM => {
            let mut item = NbtCompound::new();
            item.insert(ID, hover.remove(ID)?);
            move_field(hover, &mut item, COUNT);
            move_field(hover, &mut item, COMPONENTS);
            NbtTag::Compound(item)
        }
        SHOW_ENTITY => {
            let mut entity = NbtCompound::new();
            entity.insert(TYPE, hover.remove(ID)?);
            entity.insert(ID, hover.remove(UUID)?);
            move_field(hover, &mut entity, NAME);
            NbtTag::Compound(entity)
        }
        _ => return None,
    };
    Some(event(action, CONTENTS, contents))
}

fn hover_up(hover: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(hover.view())?;
    let contents = hover.remove(CONTENTS)?;
    match (action.as_str(), contents) {
        (SHOW_TEXT, text) => Some(event(action, VALUE, text)),
        (SHOW_ITEM, NbtTag::Compound(mut item)) => {
            let mut hover = event(action, ID, item.remove(ID)?);
            move_field(&mut item, &mut hover, COUNT);
            move_field(&mut item, &mut hover, COMPONENTS);
            Some(hover)
        }
        (SHOW_ENTITY, NbtTag::Compound(mut entity)) => {
            let mut kind = entity.get_str(TYPE)?.into_owned();
            entity_type_up(&mut kind);
            let mut hover = event(action, ID, NbtTag::from(kind));
            hover.insert(UUID, entity.remove(ID)?);
            move_field(&mut entity, &mut hover, NAME);
            Some(hover)
        }
        _ => None,
    }
}

fn move_field(from: &mut NbtCompound, to: &mut NbtCompound, name: &str) {
    if let Some(value) = from.remove(name) {
        to.insert(name, value);
    }
}

pub(crate) fn entity_type_up(key: &mut String) {
    if let Some(row) = KeySubstitute::rows(&KEY_RENAMES, key).first() {
        *key = row.substitute.to_string();
    }
}
