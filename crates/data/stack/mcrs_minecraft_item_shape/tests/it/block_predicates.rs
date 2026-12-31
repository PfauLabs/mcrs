use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_item_shape::{CheckOnly, SHAPES_772, SHAPES_774, ShapeTable};
use mcrs_minecraft_nbt::Budget;

const CAN_BREAK_772: &str = "0c";
const CAN_BREAK_774: &str = "0f";

fn reads_whole(table: &ShapeTable<'static>, patch: &[u8]) -> bool {
    let mut input = patch;
    table
        .patch(&mut input, 0, &mut CheckOnly(&mut Budget::unlimited()))
        .is_ok()
        && input.is_empty()
}

#[test]
fn a_block_predicate_reads_its_partial_predicates_by_the_form_of_the_table() {
    let cases: [(&str, &ShapeTable<'static>, &str, &str, bool); 8] = [
        (
            "772 damage",
            &SHAPES_772,
            CAN_BREAK_772,
            "01000000000100 0a00",
            true,
        ),
        (
            "772 damage and 4",
            &SHAPES_772,
            CAN_BREAK_772,
            "01000000000200 0a00 04 0a00",
            true,
        ),
        (
            "772 refuses a Boolean",
            &SHAPES_772,
            CAN_BREAK_772,
            "0100000000010100 0a00",
            false,
        ),
        (
            "772 refuses a check of any value",
            &SHAPES_772,
            CAN_BREAK_772,
            "0100000000010006 0a00",
            false,
        ),
        (
            "774 damage",
            &SHAPES_774,
            CAN_BREAK_774,
            "0100000000010100 0a00",
            true,
        ),
        (
            "774 check of any value",
            &SHAPES_774,
            CAN_BREAK_774,
            "0100000000010006 0a00",
            true,
        ),
        (
            "774 needs a Boolean",
            &SHAPES_774,
            CAN_BREAK_774,
            "01000000000200 0a00 04 0a00",
            false,
        ),
        (
            "774 refuses an unknown predicate",
            &SHAPES_774,
            CAN_BREAK_774,
            "010000000001010e 0a00",
            false,
        ),
    ];
    for (name, table, component, value, whole) in cases {
        let patch = unhex(&format!("0100 {component} {value}").replace(' ', ""));
        assert_eq!(reads_whole(table, &patch), whole, "{name}");
    }
}
