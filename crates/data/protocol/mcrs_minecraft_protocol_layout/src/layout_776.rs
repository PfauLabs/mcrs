use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_776;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_776;
use mcrs_minecraft_item_key::item_keys::ITEM_776;
use mcrs_minecraft_item_shape::SHAPES_776;
use mcrs_minecraft_protocol_field::ENTITY_DATA_776;

use crate::layout::EMPTY;
use crate::layout::I64;
use crate::layout::Layout;
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_776;
use mcrs_minecraft_item_table::DEFAULT_PATCHES_776;

use crate::layout::Layouts;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout::STRING;
use crate::layout::TEXT;
use crate::layout::UUID;
use crate::layout_778::CHAT_TYPE;
use crate::layout_778::LAYOUTS_778;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_776 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_776 as SERVERBOUND_NAMES;

const PLAYER_CHAT: Layout = Layout::Record(&[
    Layout::VarInt,
    UUID,
    Layout::VarInt,
    Layout::Optional(&Layout::Fixed(256)),
    STRING,
    I64,
    I64,
    Layout::List(&Layout::Holder(&Layout::Fixed(256))),
    Layout::Optional(&TEXT),
    Layout::Switch(&[EMPTY, EMPTY, Layout::List(&I64)]),
    CHAT_TYPE,
    Layout::Rest,
]);

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[PacketTable {
    state: ConnectionState::Game,
    side: PacketSide::Clientbound,
    packets: &[PacketLayout::new("player_chat", PLAYER_CHAT)],
}];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_778));

pub(crate) static LAYOUTS_776: Layouts = Layouts {
    protocol: 776,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_776),
    base: Some(&LAYOUTS_778),
    stacks: SHAPES_776,
    entity_data: ENTITY_DATA_776,
    items: Some(&ITEM_776),
    data_component_types: Some(&DATA_COMPONENT_TYPE_776),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_776),
    entity_types: Some(&mcrs_minecraft_entity_type_key::entity_type_keys::ENTITY_TYPE_776),
    block_entity_types: Some(
        &mcrs_minecraft_block_key::block_entity_type_keys::BLOCK_ENTITY_TYPE_776,
    ),
    particle_types: Some(&mcrs_minecraft_particle_key::particle_type_keys::PARTICLE_TYPE_776),
    slot_displays: Some(&mcrs_minecraft_recipe_key::slot_display_keys::SLOT_DISPLAY_776),
    attributes: None,
    consume_effect_types: None,
    decorated_pot_patterns: None,
    default_patches: Some(&DEFAULT_PATCHES_776),
    component_defaults: Some(&COMPONENT_DEFAULTS_776),
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
