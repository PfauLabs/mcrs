use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_stack_fixtures as fixtures;
use mcrs_minecraft_item_stack_fixtures::GoldenCase;
use mcrs_minecraft_item_stack_fixtures::GoldenSet;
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

pub(crate) fn unhex(hex: &str) -> Vec<u8> {
    fixtures::unhex(hex).expect("the test holds hex digits")
}

pub(crate) fn golden_cases(set: GoldenSet) -> Vec<GoldenCase> {
    fixtures::golden_cases(set).expect("the golden has every field")
}
