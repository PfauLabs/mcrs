use mcrs_minecraft_item_shape::SHAPES_772;

use crate::layout::Layouts;
use crate::layout_772::LAYOUTS_772;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_771 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_771 as SERVERBOUND_NAMES;

pub static LAYOUTS_771: Layouts = Layouts {
    protocol: 771,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_772),
    base: Some(&LAYOUTS_772),
    names: [CLIENTBOUND_NAMES, SERVERBOUND_NAMES],
    stacks: SHAPES_772,
    tables: &[],
};
