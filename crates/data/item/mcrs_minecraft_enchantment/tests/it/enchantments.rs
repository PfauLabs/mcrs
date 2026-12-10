use std::num::NonZeroU8;

use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_resource_id::Id;

fn level(enchantment: u16, level: u8) -> EnchantmentLevel {
    EnchantmentLevel {
        enchantment: Id::checked(enchantment, 1 << 16).expect("an id in range"),
        level: NonZeroU8::new(level).expect("the test levels are not zero"),
    }
}

#[test]
fn the_constructor_takes_strictly_ascending_ids_only() {
    let cases: [(&[EnchantmentLevel], bool); 5] = [
        (&[], true),
        (&[level(33, 5), level(40, 1)], true),
        (&[level(40, 1), level(33, 5)], false),
        (&[level(33, 1), level(33, 2)], false),
        (&[level(33, 1), level(40, 1), level(40, 1)], false),
    ];
    for (levels, accepted) in cases {
        assert_eq!(Enchantments::new(levels).is_some(), accepted, "{levels:?}");
    }
}

#[test]
fn a_built_value_lists_its_entries_and_finds_each_level() {
    let levels = [level(33, 5), level(40, 255)];
    let held = Enchantments::new(&levels).expect("ascending ids");
    assert_eq!(held.iter().collect::<Vec<_>>(), levels);
    assert_eq!(held.level(levels[1].enchantment), NonZeroU8::new(255));
    assert_eq!(held.level(Id::checked(1, 1 << 16).expect("an id")), None);
}
