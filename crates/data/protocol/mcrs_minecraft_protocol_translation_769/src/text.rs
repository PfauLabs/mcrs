use mcrs_minecraft_item_shape::ShapeError;
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, Mapped, child_mut, json_to_text, text_to_json,
};
use mcrs_minecraft_text::field_name::{
    ACTION, EXTRA, HOVER_EVENT, NAME, SEPARATOR, SHOW_ENTITY, SHOW_ITEM, SHOW_TEXT, VALUE, WITH,
};

use crate::body::HOVERS;
use crate::event::{self, OLDER_HOVER_EVENT};

pub(crate) type ItemUp = fn(&mut NbtCompound) -> HoverItem;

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

pub(crate) fn to_json(hovers: &Hovers, text: &mut NbtTag) -> Result<u64, ShapeError> {
    remove_hovers(text, HOVER_EVENT);
    let degraded = hovers.tree(text);
    *text = NbtTag::String(text_to_json(text).map_err(|_| ShapeError::Malformed)?);
    Ok(degraded)
}

pub(crate) fn json(text: &mut NbtTag) -> u64 {
    to_json(&HOVERS, text).unwrap_or(1)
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
        return 0;
    };
    *text = parsed;
    remove_hovers(text, OLDER_HOVER_EVENT);
    up(text, |_| HoverItem::Removed)
}

pub(crate) fn up(text: &mut NbtTag, item: ItemUp) -> u64 {
    let mut pruned = 0u64;
    each_text(text, &mut |text| {
        pruned = pruned.saturating_add(events_up(text, item));
    });
    pruned
}

fn events_up(text: &mut NbtCompound, item: ItemUp) -> u64 {
    let mut mapped = Mapped::default();
    event::up(text, &mut mapped);
    let Some(NbtTag::Compound(hover)) = child_mut(text, HOVER_EVENT) else {
        return mapped.dropped;
    };
    let field = match hover.get_string(ACTION) {
        Some(SHOW_ITEM) => {
            return match item(hover) {
                HoverItem::Kept(pruned) => mapped.dropped.saturating_add(pruned),
                HoverItem::Removed => {
                    event::take(text, HOVER_EVENT);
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
