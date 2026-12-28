use alloc::format;
use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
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

pub(crate) fn take(compound: &mut NbtCompound, name: &str) -> Option<NbtTag> {
    let mut taken = compound.child_tags.extract_if(.., |(key, _)| key == name);
    taken.next().map(|(_, value)| value)
}

fn rename(
    text: &mut NbtCompound,
    names: &Names,
    form: fn(&mut NbtCompound) -> Option<NbtCompound>,
) -> u64 {
    let mut lost = 0u64;
    text.child_tags.retain_mut(|(name, event)| {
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
        *name = names.to.to_string();
        *event = NbtTag::Compound(form);
        true
    });
    lost
}

fn action(event: &NbtCompound) -> Option<String> {
    event.get_string(ACTION).map(ToString::to_string)
}

fn event(action: String, field: &str, value: impl Into<NbtTag>) -> NbtCompound {
    let mut event = NbtCompound::new();
    event.put_string(ACTION, action);
    event.put(field, value);
    event
}

fn click_down(click: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(click)?;
    let text = |field| click.get_string(field).map(ToString::to_string);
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
    Some(event(action, VALUE, NbtTag::String(value)))
}

fn page(tag: &NbtTag) -> Option<String> {
    Some(match tag {
        NbtTag::Byte(page) => page.to_string(),
        NbtTag::Short(page) => page.to_string(),
        NbtTag::Int(page) => page.to_string(),
        NbtTag::Long(page) => page.to_string(),
        _ => return None,
    })
}

fn click_up(click: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(click)?;
    let value = click.get_string(VALUE)?.to_string();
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
    Some(event(action, field, NbtTag::String(value)))
}

fn hover_down(hover: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(hover)?;
    let contents = match action.as_str() {
        SHOW_TEXT => take(hover, VALUE)?,
        SHOW_ITEM => {
            let mut item = NbtCompound::new();
            item.put(ID, take(hover, ID)?);
            move_field(hover, &mut item, COUNT);
            move_field(hover, &mut item, COMPONENTS);
            NbtTag::Compound(item)
        }
        SHOW_ENTITY => {
            let mut entity = NbtCompound::new();
            entity.put(TYPE, take(hover, ID)?);
            entity.put(ID, take(hover, UUID)?);
            move_field(hover, &mut entity, NAME);
            NbtTag::Compound(entity)
        }
        _ => return None,
    };
    Some(event(action, CONTENTS, contents))
}

fn hover_up(hover: &mut NbtCompound) -> Option<NbtCompound> {
    let action = action(hover)?;
    let contents = take(hover, CONTENTS)?;
    match (action.as_str(), contents) {
        (SHOW_TEXT, text) => Some(event(action, VALUE, text)),
        (SHOW_ITEM, NbtTag::Compound(mut item)) => {
            let mut hover = event(action, ID, take(&mut item, ID)?);
            move_field(&mut item, &mut hover, COUNT);
            move_field(&mut item, &mut hover, COMPONENTS);
            Some(hover)
        }
        (SHOW_ENTITY, NbtTag::Compound(mut entity)) => {
            let mut kind = entity.get_string(TYPE)?.to_string();
            entity_type_up(&mut kind);
            let mut hover = event(action, ID, NbtTag::String(kind));
            hover.put(UUID, take(&mut entity, ID)?);
            move_field(&mut entity, &mut hover, NAME);
            Some(hover)
        }
        _ => None,
    }
}

fn move_field(from: &mut NbtCompound, to: &mut NbtCompound, name: &str) {
    if let Some(value) = take(from, name) {
        to.put(name, value);
    }
}

pub(crate) fn entity_type_up(key: &mut String) {
    if let Some(row) = KeySubstitute::rows(&KEY_RENAMES, key).first() {
        *key = row.substitute.to_string();
    }
}
