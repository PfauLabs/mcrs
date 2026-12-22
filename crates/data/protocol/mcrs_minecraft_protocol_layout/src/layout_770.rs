use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_770;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_770;
use mcrs_minecraft_item_key::item_keys::ITEM_770;
use mcrs_minecraft_item_shape::SHAPES_770;
use mcrs_minecraft_item_table::DEFAULT_PATCHES_770;
use mcrs_minecraft_protocol_field::ENTITY_DATA_772;

use crate::layout::IdKind;
use crate::layout::Layout;
use crate::layout::Layouts;
use crate::layout::POSITION;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout::TEXT;
use crate::layout_771::LAYOUTS_771;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_770 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_770 as SERVERBOUND_NAMES;

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const PLAY_CLIENTBOUND: &[PacketLayout] = &[
    PacketLayout::new(
        "block_update",
        Layout::Record(&[POSITION, Layout::Id(IdKind::BlockState)]),
    ),
    PacketLayout::new("server_data", Layout::Record(&[TEXT, Layout::Rest])),
];

const TABLES: &[PacketTable] = &[PacketTable {
    state: ConnectionState::Game,
    side: PacketSide::Clientbound,
    packets: PLAY_CLIENTBOUND,
}];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_771));

pub(crate) static LAYOUTS_770: Layouts = Layouts {
    protocol: 770,
    command_arguments: &mcrs_minecraft_command_tree::COMMAND_ARGUMENTS_770,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_770),
    base: Some(&LAYOUTS_771),
    stacks: SHAPES_770,
    entity_data: ENTITY_DATA_772,
    items: Some(&ITEM_770),
    data_component_types: Some(&DATA_COMPONENT_TYPE_770),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_770),
    entity_types: Some(&mcrs_minecraft_entity_type_key::entity_type_keys::ENTITY_TYPE_770),
    block_entity_types: Some(
        &mcrs_minecraft_block_key::block_entity_type_keys::BLOCK_ENTITY_TYPE_770,
    ),
    particle_types: Some(&mcrs_minecraft_particle_key::particle_type_keys::PARTICLE_TYPE_770),
    slot_displays: Some(&mcrs_minecraft_recipe_key::slot_display_keys::SLOT_DISPLAY_770),
    attributes: Some(&mcrs_minecraft_attribute_key::attribute_keys::ATTRIBUTE_770),
    environment_attributes: None,
    test_environment_definition_types: Some(&mcrs_minecraft_game_registries::test_environment_definition_type_keys::TEST_ENVIRONMENT_DEFINITION_TYPE_770),
    entity_sub_predicate_types: Some(&mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::ENTITY_SUB_PREDICATE_TYPE_770),
    custom_stats: Some(&mcrs_minecraft_predicate_key::custom_stat_keys::CUSTOM_STAT_770),
    enchantment_effect_component_types: Some(&mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::ENCHANTMENT_EFFECT_COMPONENT_TYPE_770),
    enchantment_entity_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::ENCHANTMENT_ENTITY_EFFECT_TYPE_770),
    enchantment_level_based_value_types: Some(&mcrs_minecraft_enchantment_key::enchantment_level_based_value_type_keys::ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_770),
    enchantment_location_based_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_770),
    enchantment_value_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::ENCHANTMENT_VALUE_EFFECT_TYPE_770),
    consume_effect_types: None,
    decorated_pot_patterns: None,
    default_patches: Some(&DEFAULT_PATCHES_770),
    component_defaults: None,
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
