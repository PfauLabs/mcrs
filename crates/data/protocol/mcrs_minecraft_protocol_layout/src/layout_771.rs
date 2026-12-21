use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_772;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_772;
use mcrs_minecraft_item_key::item_keys::ITEM_771;
use mcrs_minecraft_item_shape::SHAPES_772;
use mcrs_minecraft_protocol_field::ENTITY_DATA_772;

use mcrs_minecraft_item_table::DEFAULT_PATCHES_771;

use crate::layout::Layouts;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout_772::LAYOUTS_772;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_771 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_771 as SERVERBOUND_NAMES;

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_772));

pub(crate) static LAYOUTS_771: Layouts = Layouts {
    protocol: 771,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_771),
    base: Some(&LAYOUTS_772),
    stacks: SHAPES_772,
    entity_data: ENTITY_DATA_772,
    items: Some(&ITEM_771),
    data_component_types: Some(&DATA_COMPONENT_TYPE_772),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_772),
    default_patches: Some(&DEFAULT_PATCHES_771),
    component_defaults: None,
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
