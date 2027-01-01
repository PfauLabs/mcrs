use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_goals::KeyedRandom;
use mcrs_minecraft_goals::Part;
use mcrs_minecraft_random::WorldSeed;

#[test]
fn a_stream_absorbs_the_high_word_of_the_key_before_the_low_word() {
    let mut random = KeyedRandom::new(
        WorldSeed(7),
        &EntityUuid::from_u128(1 << 64 | 2),
        100,
        Part(1),
    );
    assert_eq!(
        random.next_u64(),
        0x6C33_1228_048B_6B72,
        "SplitMix64 over the seed, the words 1 and 2, the tick and the part"
    );
}
