use alloc::format;
use alloc::string::{String, ToString};

use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, Mapped, child_mut, json_to_text, substitute_of, text_to_json,
};
use mcrs_minecraft_text::field_name::{
    ACTION, CLICK_EVENT, COMPONENTS, EXTRA, HOVER_EVENT, ID, NAME, SEPARATOR, SHOW_ENTITY,
    SHOW_ITEM, SHOW_TEXT, TYPE, UUID, VALUE, WITH,
};

use crate::data::KEY_RENAMES;

const OLDER_HOVER_EVENT: &str = "hoverEvent";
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
const SCHEMES: [&str; 2] = ["http", "https"];

pub(crate) type ItemUp = fn(&mut NbtCompound) -> HoverItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Conversion {
    Done(u64),
    Failed,
}

impl Conversion {
    pub(crate) fn lost(self) -> u64 {
        match self {
            Self::Done(lost) => lost,
            Self::Failed => 1,
        }
    }
}

struct Names {
    from: &'static str,
    to: &'static str,
}

pub(crate) fn events_down(text: &mut NbtCompound, mapped: &mut Mapped) {
    let click = Names {
        from: CLICK_EVENT,
        to: OLDER_CLICK_EVENT,
    };
    let hover = Names {
        from: HOVER_EVENT,
        to: OLDER_HOVER_EVENT,
    };
    rename(text, &click, click_down, mapped);
    rename(text, &hover, hover_down, mapped);
}

fn events_up(text: &mut NbtCompound, mapped: &mut Mapped) {
    let click = Names {
        from: OLDER_CLICK_EVENT,
        to: CLICK_EVENT,
    };
    let hover = Names {
        from: OLDER_HOVER_EVENT,
        to: HOVER_EVENT,
    };
    rename(text, &click, click_up, mapped);
    rename(text, &hover, hover_up, mapped);
}

pub(crate) fn take(compound: &mut NbtCompound, name: &str) -> Option<NbtTag> {
    let mut taken = compound.child_tags.extract_if(.., |(key, _)| key == name);
    taken.next().map(|(_, value)| value)
}

fn rename(
    text: &mut NbtCompound,
    names: &Names,
    form: fn(&mut NbtCompound) -> Option<NbtCompound>,
    mapped: &mut Mapped,
) {
    text.child_tags.retain_mut(|(name, event)| {
        if name != names.from {
            return true;
        }
        mapped.changed = true;
        let form = match event {
            NbtTag::Compound(event) => form(event),
            _ => None,
        };
        let Some(form) = form else {
            mapped.dropped = mapped.dropped.saturating_add(1);
            return false;
        };
        *name = names.to.to_string();
        *event = NbtTag::Compound(form);
        true
    });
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
        OPEN_URL => {
            let (scheme, _) = value.split_once(':')?;
            if !SCHEMES.contains(&scheme) {
                return None;
            }
            URL
        }
        RUN_COMMAND | SUGGEST_COMMAND => COMMAND,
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
    if let Some(newer) = substitute_of(&KEY_RENAMES, key) {
        *key = newer.to_string();
    }
}

fn each_text(tag: &mut NbtTag, visit: &mut impl FnMut(&mut NbtCompound)) {
    match tag {
        NbtTag::List(texts) => texts.iter_mut().for_each(|text| each_text(text, visit)),
        NbtTag::Compound(text) => {
            for (name, child) in &mut text.child_tags {
                if matches!(name.as_str(), EXTRA | WITH | SEPARATOR) {
                    each_text(child, visit);
                }
            }
            visit(text);
        }
        _ => {}
    }
}

fn remove_hovers(text: &mut NbtTag, hover: &str) {
    each_text(text, &mut |text| {
        text.child_tags.retain(|(name, _)| name != hover);
    });
}

pub(crate) fn to_json(hovers: &Hovers, text: &mut NbtTag) -> Conversion {
    remove_hovers(text, HOVER_EVENT);
    let degraded = hovers.tree(text);
    let Ok(json) = text_to_json(text) else {
        return Conversion::Failed;
    };
    *text = NbtTag::String(json);
    Conversion::Done(degraded)
}

pub(crate) fn from_json(text: &mut NbtTag) -> u64 {
    let NbtTag::String(json) = text else {
        return 0;
    };
    let parsed = json_to_text(json).filter(|tag| {
        matches!(
            tag,
            NbtTag::String(_) | NbtTag::Compound(_) | NbtTag::List(_)
        )
    });
    let Some(parsed) = parsed else {
        return 1;
    };
    *text = parsed;
    remove_hovers(text, OLDER_HOVER_EVENT);
    up(text, |_| HoverItem::Removed)
}

pub(crate) fn up(text: &mut NbtTag, item: ItemUp) -> u64 {
    let mut pruned = 0u64;
    each_text(text, &mut |text| {
        pruned = pruned.saturating_add(hover_text_up(text, item));
    });
    pruned
}

fn hover_text_up(text: &mut NbtCompound, item: ItemUp) -> u64 {
    let mut mapped = Mapped::default();
    events_up(text, &mut mapped);
    let Some(NbtTag::Compound(hover)) = child_mut(text, HOVER_EVENT) else {
        return mapped.dropped;
    };
    let field = match hover.get_string(ACTION) {
        Some(SHOW_ITEM) => {
            return match item(hover) {
                HoverItem::Kept(pruned) => mapped.dropped.saturating_add(pruned),
                HoverItem::Removed => {
                    take(text, HOVER_EVENT);
                    mapped.dropped.saturating_add(1)
                }
            };
        }
        Some(SHOW_ENTITY) => NAME,
        Some(SHOW_TEXT) => VALUE,
        _ => return mapped.dropped,
    };
    let nested = child_mut(hover, field).map_or(0, |text| up(text, item));
    mapped.dropped.saturating_add(nested)
}
