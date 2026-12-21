use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DATA_COMPONENT_PREDICATE_TYPE_773;
use mcrs_minecraft_item_component_key::data_component_type_keys::DATA_COMPONENT_TYPE_773;
use mcrs_minecraft_item_key::item_keys::ITEM_773;
use mcrs_minecraft_item_shape::SHAPES_773;
use mcrs_minecraft_item_table::COMPONENT_DEFAULTS_773;
use mcrs_minecraft_protocol_field::ENTITY_DATA_773;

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
    stacks: SHAPES_773,
    entity_data: ENTITY_DATA_773,
    items: Some(&ITEM_773),
    data_component_types: Some(&DATA_COMPONENT_TYPE_773),
    data_component_predicate_types: Some(&DATA_COMPONENT_PREDICATE_TYPE_773),
    entity_types: Some(&mcrs_minecraft_entity_type_key::entity_type_keys::ENTITY_TYPE_773),
    block_entity_types: Some(
        &mcrs_minecraft_block_key::block_entity_type_keys::BLOCK_ENTITY_TYPE_773,
    ),
    particle_types: Some(&mcrs_minecraft_particle_key::particle_type_keys::PARTICLE_TYPE_773),
    slot_displays: Some(&mcrs_minecraft_recipe_key::slot_display_keys::SLOT_DISPLAY_773),
    attributes: Some(&mcrs_minecraft_attribute_key::attribute_keys::ATTRIBUTE_773),
    consume_effect_types: Some(
        &mcrs_minecraft_item_component_key::consume_effect_type_keys::CONSUME_EFFECT_TYPE_773,
    ),
    decorated_pot_patterns: Some(&crate::registry_ids::v773::decorated_pot_pattern::KEYS),
    default_patches: None,
    component_defaults: Some(&COMPONENT_DEFAULTS_773),
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
