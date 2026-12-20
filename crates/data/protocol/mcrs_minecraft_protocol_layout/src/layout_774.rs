use mcrs_minecraft_item_shape::SHAPES_774;

use crate::layout::Layouts;
use crate::layout_775::LAYOUTS_775;
use crate::packet_names::PACKET_NAMES_774;

pub const LEVEL_PARTICLES_HEAD_774: usize = 46;

#[must_use]
pub fn serializer_774(id: i32) -> Option<i32> {
    match id {
        0..=21 => Some(id),
        23 => Some(22),
        25..=28 => Some(id.saturating_sub(2)),
        30 => Some(27),
        32..=42 => Some(id.saturating_sub(4)),
        _ => None,
    }
}

pub static LAYOUTS_774: Layouts = Layouts {
    base: Some(&LAYOUTS_775),
    names: PACKET_NAMES_774,
    stacks: SHAPES_774,
    tables: &[],
};
