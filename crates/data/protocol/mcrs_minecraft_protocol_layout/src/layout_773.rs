use mcrs_minecraft_item_shape::SHAPES_773;

use crate::layout::Layouts;
use crate::layout_774::LAYOUTS_774;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_773 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_773 as SERVERBOUND_NAMES;

pub(crate) static LAYOUTS_773: Layouts = Layouts {
    protocol: 773,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_773),
    base: Some(&LAYOUTS_774),
    names: [CLIENTBOUND_NAMES, SERVERBOUND_NAMES],
    stacks: SHAPES_773,
    tables: &[],
};
