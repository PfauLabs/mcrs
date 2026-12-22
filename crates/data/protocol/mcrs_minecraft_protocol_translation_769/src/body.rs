use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_rules::{Hovers, ObjectContent, any_uuid};

use crate::data::KEY_SUBSTITUTES;
use crate::{event, saved, text};

pub(crate) static HOVERS: Hovers = Hovers {
    layouts: LayoutPair::above(PROTOCOL_1_21_4),
    keys: &KEY_SUBSTITUTES,
    item: saved::item_down,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: Some(event::down),
};

pub(crate) fn text_up(text: &mut NbtTag) -> u64 {
    text::up(text, saved::item_up)
}

pub(crate) fn json(text: &mut NbtTag) -> u64 {
    text::to_json(&HOVERS, text).unwrap_or(1)
}
