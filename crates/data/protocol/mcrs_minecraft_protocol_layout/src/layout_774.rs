use mcrs_minecraft_item_shape::SHAPES_774;

use crate::layout::Layouts;
use crate::layout_775::LAYOUTS_775;
use crate::packet_names::PACKET_NAMES_774;

pub static LAYOUTS_774: Layouts = Layouts {
    protocol: 774,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_774),
    base: Some(&LAYOUTS_775),
    names: PACKET_NAMES_774,
    stacks: SHAPES_774,
    tables: &[],
};
