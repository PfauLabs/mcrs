use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_775;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_775;
use mcrs_minecraft_item_key::item_keys::ITEM_775;
use mcrs_minecraft_item_shape::SHAPES_775;
use mcrs_minecraft_protocol_field::ENTITY_DATA_775;

use crate::layout::BYTE;
use crate::layout::Layout;
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_775;
use mcrs_minecraft_item_table::DEFAULT_PATCHES_775;

use crate::layout::Layouts;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout::STRING;
use crate::layout::TEXT;
use crate::layout_776::LAYOUTS_776;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_775 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_775 as SERVERBOUND_NAMES;

const TEAM: Layout = Layout::Record(&[
    TEXT,
    BYTE,
    Layout::VarInt,
    Layout::VarInt,
    Layout::VarInt,
    TEXT,
    TEXT,
    Layout::Rest,
]);

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[PacketTable {
    state: ConnectionState::Game,
    side: PacketSide::Clientbound,
    packets: &[PacketLayout::new(
        "set_player_team",
        Layout::Record(&[
            STRING,
            Layout::Switch(&[TEAM, Layout::Rest, TEAM, Layout::Rest, Layout::Rest]),
        ]),
    )],
}];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_776));

pub(crate) static LAYOUTS_775: Layouts = Layouts {
    protocol: 775,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_775),
    base: Some(&LAYOUTS_776),
    stacks: SHAPES_775,
    entity_data: ENTITY_DATA_775,
    items: Some(&ITEM_775),
    data_component_types: Some(&DATA_COMPONENT_TYPE_775),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_775),
    entity_types: Some(&mcrs_minecraft_entity_type_key::entity_type_keys::ENTITY_TYPE_775),
    block_entity_types: Some(
        &mcrs_minecraft_block_key::block_entity_type_keys::BLOCK_ENTITY_TYPE_775,
    ),
    particle_types: Some(&mcrs_minecraft_particle_key::particle_type_keys::PARTICLE_TYPE_775),
    slot_displays: Some(&mcrs_minecraft_recipe_key::slot_display_keys::SLOT_DISPLAY_775),
    attributes: None,
    consume_effect_types: None,
    decorated_pot_patterns: None,
    default_patches: Some(&DEFAULT_PATCHES_775),
    component_defaults: Some(&COMPONENT_DEFAULTS_775),
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
