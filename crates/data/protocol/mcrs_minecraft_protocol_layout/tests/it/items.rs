use crate::layouts_778;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_layout::layouts;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{SHAPES_776, SHAPES_777};
use mcrs_minecraft_protocol_layout::LayoutError;
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_layout::Walker;

pub(crate) const MAGIC: &[u8] = b"MCRSCAP\x01";

const COMPONENTS_772: &str = "attribute_modifiers axolotl/variant banner_patterns base_color bees \
    block_entity_data block_state blocks_attacks bucket_entity_data bundle_contents can_break \
    can_place_on charged_projectiles consumable container container_loot custom_data \
    custom_model_data custom_name damage damage_resistant death_protection dyed_color enchantable \
    enchantment_glint_override enchantments entity_data equippable firework_explosion fireworks \
    food glider instrument intangible_projectile item_model item_name jukebox_playable lock \
    lodestone_tracker lore map_color map_decorations map_id max_damage note_block_sound \
    ominous_bottle_amplifier potion_contents profile rarity recipes repair_cost repairable \
    stored_enchantments suspicious_stew_effects tool tooltip_display tooltip_style trim \
    tropical_fish/base_color tropical_fish/pattern tropical_fish/pattern_color unbreakable \
    use_cooldown use_remainder weapon writable_book_content written_book_content";

const COMPONENTS_778: &str = "attribute_modifiers axolotl/variant banner_patterns base_color \
    bees block_entity_data block_state bucket_entity_data bundle_contents can_break can_place_on \
    charged_projectiles consumable container container_loot custom_data custom_model_data \
    custom_name damage dyed_color enchantment_glint_override enchantments entity_data equippable \
    firework_explosion fireworks food glider item_name lodestone_tracker lore map_decorations \
    map_id max_damage ominous_bottle_amplifier potion_contents profile rarity repair_cost \
    stored_enchantments suspicious_stew_effects tool tooltip_display tooltip_style trim \
    tropical_fish/base_color tropical_fish/pattern tropical_fish/pattern_color unbreakable \
    use_cooldown use_remainder weapon writable_book_content written_book_content";

const COMPONENTS_776: &str = "attribute_modifiers axolotl/variant banner_patterns base_color bees \
    block_entity_data block_state blocks_attacks bucket_entity_data bundle_contents can_break \
    can_place_on charged_projectiles consumable container container_loot custom_data \
    custom_model_data custom_name damage damage_resistant death_protection dyed_color enchantable \
    enchantment_glint_override enchantments entity_data equippable firework_explosion fireworks \
    food glider instrument intangible_projectile item_model item_name lock lodestone_tracker lore \
    map_color map_decorations map_id max_damage note_block_sound ominous_bottle_amplifier \
    pot_decorations potion_contents profile rarity recipes repair_cost repairable \
    stored_enchantments suspicious_stew_effects tool tooltip_display tooltip_style trim \
    tropical_fish/base_color tropical_fish/pattern tropical_fish/pattern_color unbreakable \
    use_cooldown use_remainder weapon writable_book_content written_book_content";

const COMPONENTS_777: &str = "attribute_modifiers axolotl/variant banner_patterns base_color bees block_entity_data \
    block_state blocks_attacks bucket_entity_data bundle_contents can_break can_place_on \
    charged_projectiles consumable container container_loot custom_data custom_model_data \
    custom_name damage damage_resistant death_protection dyed_color enchantable \
    enchantment_glint_override enchantments entity_data equippable firework_explosion \
    fireworks food glider intangible_projectile item_model item_name lock lodestone_tracker \
    lore map_decorations map_id max_damage note_block_sound ominous_bottle_amplifier \
    potion_contents profile rarity recipes repair_cost repairable stored_enchantments \
    suspicious_stew_effects tool tooltip_display tooltip_style trim tropical_fish/base_color \
    tropical_fish/pattern tropical_fish/pattern_color unbreakable use_cooldown use_remainder \
    weapon writable_book_content written_book_content";

#[derive(Default)]
struct Decoded {
    frames: usize,
    components: BTreeSet<String>,
    failures: BTreeMap<String, (usize, LayoutError)>,
}

pub(crate) fn read_json(protocol: i32, file: &str) -> BTreeMap<String, Vec<String>> {
    let path = format!(
        "{}/assets/mcrs/protocol_translation/{protocol}/{file}",
        std::fs::canonicalize("../../../..").unwrap().display()
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

pub(crate) fn capture(protocol: i32) -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/{protocol}-items.cap",
        std::path::Path::new(".").display()
    );
    std::fs::read(path).unwrap()
}

pub(crate) fn be(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0, |value, byte| value << 8 | u32::from(*byte))
}

pub(crate) fn var_int(input: &mut &[u8]) -> u32 {
    let mut value = 0;
    for shift in (0..35).step_by(7) {
        let (byte, rest) = input.split_first().unwrap();
        *input = rest;
        value |= u32::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    value
}

fn decode(protocol: i32, layouts: &Layouts) -> Decoded {
    let packets = read_json(protocol, "packets.json");
    let registries = read_json(protocol, "registries.json");
    let types = &registries["minecraft:data_component_type"];
    let bytes = capture(protocol);
    let mut decoded = Decoded::default();
    let mut seen = Vec::new();
    let mut rest = bytes.strip_prefix(MAGIC).unwrap();
    while !rest.is_empty() {
        let (head, tail) = rest.split_at_checked(18).unwrap();
        let length = usize::try_from(be(&head[14..18])).unwrap();
        let (mut packet, tail) = tail.split_at_checked(length).unwrap();
        rest = tail;
        assert_eq!(be(&head[10..14]), u32::try_from(protocol).unwrap());
        let (side, side_kind) = if head[8] == 0 {
            ("serverbound", PacketSide::Serverbound)
        } else {
            ("clientbound", PacketSide::Clientbound)
        };
        let (state, state_kind) = [
            ("handshake", ConnectionState::Handshaking),
            ("status", ConnectionState::Status),
            ("login", ConnectionState::Login),
            ("configuration", ConnectionState::Configuration),
            ("play", ConnectionState::Game),
        ][usize::from(head[9])];
        let table = format!("{state}/{side}");
        let id = usize::try_from(var_int(&mut packet)).unwrap();
        let name = packets[&table][id].trim_start_matches("minecraft:");
        decoded.frames += 1;
        seen.clear();
        let result = layouts
            .find(state_kind, side_kind, name)
            .ok_or(LayoutError::Undescribed("the packet"))
            .and_then(|layout| {
                Walker::new(layouts.stacks, |kind| seen.push(kind)).body(layout, packet)
            });
        match result {
            Ok(()) => decoded.components.extend(
                seen.iter()
                    .map(|kind| types[usize::from(*kind)].trim_start_matches("minecraft:"))
                    .map(String::from),
            ),
            Err(error) => {
                let key = format!("{table} {name}");
                decoded.failures.entry(key).or_insert((0, error)).0 += 1;
            }
        }
    }
    decoded
}

#[test]
fn every_item_stack_of_a_session_decodes_with_the_component_shapes_of_its_version() {
    let layouts_776 = Layouts {
        stacks: SHAPES_776,
        ..*layouts_778()
    };
    let layouts_777 = Layouts {
        stacks: SHAPES_777,
        ..*layouts_778()
    };
    for (protocol, layouts, expected) in [
        (772, layouts_772(), COMPONENTS_772),
        (776, &layouts_776, COMPONENTS_776),
        (777, &layouts_777, COMPONENTS_777),
        (778, layouts_778(), COMPONENTS_778),
    ] {
        let decoded = decode(protocol, layouts);
        assert!(decoded.frames > 0, "the fixture of {protocol} has frames");
        assert_eq!(decoded.failures, BTreeMap::new(), "{protocol}");
        let expected = expected.split_whitespace().map(String::from).collect();
        assert_eq!(decoded.components, expected, "{protocol}");
    }
}

#[test]
fn the_component_shapes_of_another_version_reject_the_stacks_of_a_session() {
    let crossed = Layouts {
        stacks: SHAPES,
        ..*layouts_772()
    };
    assert_ne!(decode(772, &crossed).failures, BTreeMap::new());
    let newer = Layouts {
        stacks: SHAPES_777,
        ..*layouts_778()
    };
    assert_ne!(decode(776, &newer).failures, BTreeMap::new());
}

fn layouts_772() -> &'static Layouts {
    layouts(772).unwrap()
}
