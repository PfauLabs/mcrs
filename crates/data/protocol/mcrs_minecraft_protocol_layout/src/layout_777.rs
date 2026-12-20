use mcrs_minecraft_item_shape::SHAPES_777;

use crate::layout::Layouts;
use crate::layout_778::LAYOUTS_778;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_777 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_777 as SERVERBOUND_NAMES;

pub(crate) static LAYOUTS_777: Layouts = Layouts {
    protocol: 777,
    level_particles_head: None,
    particles: Some(&mcrs_minecraft_particle::PARTICLES_777),
    base: Some(&LAYOUTS_778),
    names: [CLIENTBOUND_NAMES, SERVERBOUND_NAMES],
    stacks: SHAPES_777,
    tables: &[],
};
