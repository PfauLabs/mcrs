use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_774;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_774;
use mcrs_minecraft_item_key::item_keys::ITEM_774;
use mcrs_minecraft_item_shape::SHAPES_774;
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_774;
use mcrs_minecraft_protocol_field::ENTITY_DATA_774;

use crate::layout::Layouts;
use crate::layout::PacketIndex;
use crate::layout::PacketLayout;
use crate::layout::PacketTable;
use crate::layout_775::LAYOUTS_775;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol_clientbound::packet_ids::PACKET_NAMES_774 as CLIENTBOUND_NAMES;
use mcrs_minecraft_protocol_serverbound::packet_ids::PACKET_NAMES_774 as SERVERBOUND_NAMES;

const NAMES: [&[PacketNames]; 2] = [CLIENTBOUND_NAMES, SERVERBOUND_NAMES];

const TABLES: &[PacketTable] = &[];

static INDEX: [Option<&PacketLayout>; PacketIndex::size(&NAMES)] =
    PacketIndex::resolve(&NAMES, TABLES, Some(&LAYOUTS_775));

pub(crate) static LAYOUTS_774: Layouts = Layouts {
    protocol: 774,
    command_arguments: &mcrs_minecraft_command_tree::COMMAND_ARGUMENTS_774,
    level_particles_head: Some(46),
    particles: Some(&mcrs_minecraft_particle::PARTICLES_774),
    base: Some(&LAYOUTS_775),
    stacks: SHAPES_774,
    entity_data: ENTITY_DATA_774,
    items: Some(&ITEM_774),
    data_component_types: Some(&DATA_COMPONENT_TYPE_774),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_774),
    entity_types: Some(&mcrs_minecraft_entity_type_key::entity_type_keys::ENTITY_TYPE_774),
    block_entity_types: Some(
        &mcrs_minecraft_block_key::block_entity_type_keys::BLOCK_ENTITY_TYPE_774,
    ),
    particle_types: Some(&mcrs_minecraft_particle_key::particle_type_keys::PARTICLE_TYPE_774),
    slot_displays: Some(&mcrs_minecraft_recipe_key::slot_display_keys::SLOT_DISPLAY_774),
    attributes: Some(&mcrs_minecraft_attribute_key::attribute_keys::ATTRIBUTE_774),
    environment_attributes: Some(&mcrs_minecraft_environment_key::environment_attribute_keys::ENVIRONMENT_ATTRIBUTE_774),
    test_environment_definition_types: Some(&mcrs_minecraft_game_registries::test_environment_definition_type_keys::TEST_ENVIRONMENT_DEFINITION_TYPE_774),
    entity_sub_predicate_types: Some(&mcrs_minecraft_predicate_key::entity_sub_predicate_type_keys::ENTITY_SUB_PREDICATE_TYPE_774),
    custom_stats: Some(&mcrs_minecraft_predicate_key::custom_stat_keys::CUSTOM_STAT_774),
    enchantment_effect_component_types: Some(&mcrs_minecraft_enchantment_key::enchantment_effect_component_type_keys::ENCHANTMENT_EFFECT_COMPONENT_TYPE_774),
    enchantment_entity_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_entity_effect_type_keys::ENCHANTMENT_ENTITY_EFFECT_TYPE_774),
    enchantment_level_based_value_types: Some(&mcrs_minecraft_enchantment_key::enchantment_level_based_value_type_keys::ENCHANTMENT_LEVEL_BASED_VALUE_TYPE_774),
    enchantment_location_based_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_location_based_effect_type_keys::ENCHANTMENT_LOCATION_BASED_EFFECT_TYPE_774),
    enchantment_value_effect_types: Some(&mcrs_minecraft_enchantment_key::enchantment_value_effect_type_keys::ENCHANTMENT_VALUE_EFFECT_TYPE_774),
    consume_effect_types: Some(
        &mcrs_minecraft_item_component_key::consume_effect_type_keys::CONSUME_EFFECT_TYPE_774,
    ),
    decorated_pot_patterns: Some(&crate::registry_ids::v774::decorated_pot_pattern::KEYS),
    default_patches: None,
    component_defaults: Some(&COMPONENT_DEFAULTS_774),
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
