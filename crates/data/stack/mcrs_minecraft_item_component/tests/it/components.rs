use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

use mcrs_minecraft_item_component::BlockSet;
use mcrs_minecraft_item_component::BlockTagId;
use mcrs_minecraft_item_component::Food;
use mcrs_minecraft_item_component::Identifier;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component::Tool;
use mcrs_minecraft_item_component::ToolRule;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_sound::{SoundEventValue, SoundRange};

const QUIET_NAN: u32 = 0x7fc0_0000;
const NEGATIVE_NAN_WITH_PAYLOAD: u32 = 0xffc0_1234;

fn hash_of(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn assert_relation<T: PartialEq + Hash>(name: &str, left: &T, right: &T, equal: bool) {
    assert_eq!(left == right, equal, "{name}");
    if equal {
        assert_eq!(hash_of(left), hash_of(right), "the hashes of {name}");
    }
}

fn food(saturation: f32) -> Food {
    Food::new(4, saturation).expect("the nutrition is not negative")
}

fn sound(range: f32) -> SoundEventValue {
    let sound_id = ResourceLocationBuf::read("test:ping").expect("a valid identifier");
    SoundEventValue {
        sound_id,
        range: SoundRange(Some(range)),
    }
}

fn tool(default_mining_speed: f32) -> Tool {
    let mut tool = Tool::new(vec![ToolRule::new(BlockSet::Tag(BlockTagId(2)))]);
    tool.default_mining_speed = default_mining_speed;
    tool
}

#[test]
fn floats_are_equal_by_bit_pattern_with_one_nan() {
    let cases: [(&str, u32, u32, bool); 5] = [
        ("one number", 1.5_f32.to_bits(), 1.5_f32.to_bits(), true),
        ("two numbers", 1.5_f32.to_bits(), 1.25_f32.to_bits(), false),
        (
            "two NaN payloads",
            QUIET_NAN,
            NEGATIVE_NAN_WITH_PAYLOAD,
            true,
        ),
        ("a NaN and a number", QUIET_NAN, 1.5_f32.to_bits(), false),
        (
            "the two zeros",
            0.0_f32.to_bits(),
            (-0.0_f32).to_bits(),
            false,
        ),
    ];
    for (name, left, right, equal) in cases {
        let left = f32::from_bits(left);
        let right = f32::from_bits(right);
        assert_relation(&format!("food: {name}"), &food(left), &food(right), equal);
        assert_relation(&format!("tool: {name}"), &tool(left), &tool(right), equal);
        assert_relation(
            &format!("sound range: {name}"),
            &sound(left),
            &sound(right),
            equal,
        );
    }
}

#[test]
fn a_nan_keeps_its_stored_bits() {
    let saturation = food(f32::from_bits(NEGATIVE_NAN_WITH_PAYLOAD)).saturation;
    assert_eq!(saturation.to_bits(), NEGATIVE_NAN_WITH_PAYLOAD);
}

#[test]
fn constructors_accept_only_the_ranges_of_the_saved_form() {
    let rule = |speed: f32| {
        ToolRule::new(BlockSet::Tag(BlockTagId(0)))
            .with_speed(speed)
            .is_some()
    };
    let cases: [(&str, bool, bool); 14] = [
        ("repair cost -1", RepairCost::new(-1).is_some(), false),
        ("repair cost 0", RepairCost::new(0).is_some(), true),
        ("repair cost max", RepairCost::new(i32::MAX).is_some(), true),
        ("nutrition -1", Food::new(-1, 0.0).is_some(), false),
        ("nutrition 0", Food::new(0, f32::NAN).is_some(), true),
        ("speed 0", rule(0.0), false),
        ("speed -0", rule(-0.0), false),
        ("speed -1", rule(-1.0), false),
        ("speed NaN", rule(f32::NAN), false),
        ("speed infinity", rule(f32::INFINITY), false),
        ("the smallest speed", rule(f32::from_bits(1)), true),
        ("the largest speed", rule(f32::MAX), true),
        ("speed 1.5", rule(1.5), true),
        ("speed -infinity", rule(f32::NEG_INFINITY), false),
    ];
    for (name, accepted, expected) in cases {
        assert_eq!(accepted, expected, "{name}");
    }
}

#[test]
fn an_identifier_is_equal_in_its_borrowed_and_owned_forms() {
    const STICK: ResourceLocation<'static> = match ResourceLocation::new_static("minecraft:stick") {
        Ok(location) => location,
        Err(_) => panic!("a valid identifier"),
    };
    let owned = Identifier::Owned(
        ResourceLocationBuf::read("minecraft:stick").expect("a valid identifier"),
    );
    let borrowed = Identifier::Borrowed(STICK);
    assert_relation("one identifier in two forms", &owned, &borrowed, true);
    let other = Identifier::Owned(
        ResourceLocationBuf::read("minecraft:stone").expect("a valid identifier"),
    );
    assert_relation("two identifiers", &other, &borrowed, false);
}
