use mcrs_minecraft_protocol::PROTOCOL_1_21_4;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol_layout::LayoutPair;
use mcrs_minecraft_protocol_translation_rules::{
    HoverItem, Hovers, ObjectContent, any_uuid, apply_block_rules,
};

use crate::data::{BLOCK_RULES, KEY_SUBSTITUTES};

pub(crate) static HOVERS: Hovers = Hovers {
    layouts: LayoutPair::above(PROTOCOL_1_21_4),
    keys: &KEY_SUBSTITUTES,
    item: hover_item,
    uuid: any_uuid,
    atlases: &[],
    objects: ObjectContent::Keep,
    removed_clicks: &[],
    events: None,
};

fn hover_item(_: &Hovers, item: &mut NbtCompound) -> HoverItem {
    HoverItem::components(item, |_, components| {
        apply_block_rules(components, &BLOCK_RULES);
        0
    })
}
