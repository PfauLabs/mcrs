use mcrs_minecraft_item_shape::SHAPES_777;

use crate::layout::Layouts;
use crate::layout_778::LAYOUTS_778;
use crate::packet_names::PACKET_NAMES_777;

pub static LAYOUTS_777: Layouts = Layouts {
    protocol: 777,
    level_particles_head: None,
    particles: Some(&mcrs_minecraft_particle::PARTICLES_777),
    base: Some(&LAYOUTS_778),
    names: PACKET_NAMES_777,
    stacks: SHAPES_777,
    tables: &[],
};
