use mcrs_minecraft_item_shape::SHAPES_773;

use crate::layout::Layouts;
use crate::layout_774::LAYOUTS_774;
use crate::packet_names::PACKET_NAMES_773;

pub const LEVEL_PARTICLES_HEAD_773: usize = 46;

pub static LAYOUTS_773: Layouts = Layouts {
    base: Some(&LAYOUTS_774),
    names: PACKET_NAMES_773,
    stacks: SHAPES_773,
    tables: &[],
};
