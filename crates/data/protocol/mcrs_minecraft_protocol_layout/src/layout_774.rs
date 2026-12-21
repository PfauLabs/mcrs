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
    consume_effect_types: Some(
        &mcrs_minecraft_item_component_key::consume_effect_type_keys::CONSUME_EFFECT_TYPE_774,
    ),
    decorated_pot_patterns: Some(&crate::registry_ids::v774::decorated_pot_pattern::KEYS),
    default_patches: None,
    component_defaults: Some(&COMPONENT_DEFAULTS_774),
    tables: TABLES,
    index: PacketIndex::new(&NAMES, &INDEX),
};
