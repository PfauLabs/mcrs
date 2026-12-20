use mcrs_minecraft_text::parse_hyphenated_uuid;

#[test]
fn a_uuid_string_needs_the_hyphenated_form() {
    let cases = [
        ("0000000A-000b-00Cd-0000-0000000000eF", true),
        ("0000000A-000b-00Cd-0000-0000000000e", false),
        ("0000000A000b-00Cd-0000-0000000000eFF", false),
        ("0000000A000b00Cd00000000000000eF", false),
        ("{0000000A-000b-00Cd-0000-0000000000eF}", false),
    ];
    for (text, valid) in cases {
        assert_eq!(parse_hyphenated_uuid(text).is_some(), valid, "{text}");
    }
}
