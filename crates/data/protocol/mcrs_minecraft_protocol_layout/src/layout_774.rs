use mcrs_minecraft_item_shape::SHAPES_774;

use crate::layout::Layouts;
use crate::layout_775::LAYOUTS_775;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_774 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_774 as SERVERBOUND_NAMES;

pub(crate) static LAYOUTS_774: Layouts = Layouts {
    protocol: 774,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_774),
    base: Some(&LAYOUTS_775),
    names: [CLIENTBOUND_NAMES, SERVERBOUND_NAMES],
    stacks: SHAPES_774,
    tables: &[],
};
