use mcrs_minecraft_item_shape::SHAPES_773;

use crate::layout::Layouts;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout_774::LAYOUTS_774;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_773 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_773 as SERVERBOUND_NAMES;

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_774));

pub(crate) static LAYOUTS_773: Layouts = Layouts {
    protocol: 773,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_773),
    base: Some(&LAYOUTS_774),
    names: NAMES,
    stacks: SHAPES_773,
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
