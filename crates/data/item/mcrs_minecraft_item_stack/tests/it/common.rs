use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_stack_fixtures as fixtures;
use mcrs_minecraft_item_stack_fixtures::GoldenCase;
use mcrs_minecraft_item_stack_fixtures::GoldenSet;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

pub(crate) fn stack(kind: u16, count: u8) -> ItemTemplate {
    let count = Count::new(count).expect("the test counts are not zero");
    ItemTemplate::new(Kind(kind), count)
}

pub(crate) fn var_int(value: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(i32::try_from(value).expect("the test lengths fit in 32 bits"))
        .encode(&mut bytes)
        .expect("a Vec takes every byte");
    bytes
}

pub(crate) fn same(left: &NbtTag, right: &NbtTag) -> bool {
    match (left, right) {
        (NbtTag::Compound(left), NbtTag::Compound(right)) => same_map(left, right),
        (NbtTag::List(left), NbtTag::List(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| same(left, right))
        }
        _ => left == right,
    }
}

pub(crate) fn same_map(left: &NbtCompound, right: &NbtCompound) -> bool {
    left.child_tags.len() == right.child_tags.len()
        && left
            .child_tags
            .iter()
            .all(|(key, value)| right.get(key).is_some_and(|other| same(value, other)))
}

pub(crate) fn unhex(hex: &str) -> Vec<u8> {
    fixtures::unhex(hex).expect("the test holds hex digits")
}

pub(crate) fn golden_cases(set: GoldenSet) -> Vec<GoldenCase> {
    fixtures::golden_cases(set).expect("the golden has every field")
}
