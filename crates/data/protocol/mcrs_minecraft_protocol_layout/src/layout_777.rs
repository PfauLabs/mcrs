use mcrs_minecraft_item_shape::SHAPES_777;

use crate::entity_data::EntityDataTable;
use crate::layout::Layouts;
use crate::layout_775::ENTITY_DATA_775;
use crate::layout_778::LAYOUTS_778;
use crate::packet_names::PACKET_NAMES_777;

pub const ENTITY_DATA_777: EntityDataTable = ENTITY_DATA_775;

pub static LAYOUTS_777: Layouts = Layouts {
    base: Some(&LAYOUTS_778),
    names: PACKET_NAMES_777,
    stacks: SHAPES_777,
    tables: &[],
};
