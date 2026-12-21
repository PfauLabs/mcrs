use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_777;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_777;
use mcrs_minecraft_item_key::item_keys::ITEM_777;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_777;
use mcrs_minecraft_protocol_field::ENTITY_DATA_777;

use crate::layout::Layouts;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout_778::LAYOUTS_778;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_777 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_777 as SERVERBOUND_NAMES;

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_778));

pub(crate) static LAYOUTS_777: Layouts = Layouts {
    protocol: 777,
    level_particles_head: None,
    particles: Some(&mcrs_minecraft_particle::PARTICLES_777),
    base: Some(&LAYOUTS_778),
    stacks: SHAPES_777,
    entity_data: ENTITY_DATA_777,
    items: Some(&ITEM_777),
    data_component_types: Some(&DATA_COMPONENT_TYPE_777),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_777),
    default_patches: None,
    component_defaults: Some(&COMPONENT_DEFAULTS_777),
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
