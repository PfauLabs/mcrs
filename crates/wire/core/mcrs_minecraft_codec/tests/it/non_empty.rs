use mcrs_minecraft_codec::NonEmpty;

#[test]
fn reads_a_list_only_with_an_entry() {
    let cases: [(&str, Option<Vec<i32>>); 3] = [
        ("[]", None),
        ("[1]", Some(vec![1])),
        ("[1,2]", Some(vec![1, 2])),
    ];
    for (json, expected) in cases {
        let read = serde_json::from_str::<NonEmpty<i32>>(json)
            .ok()
            .map(|list| list.0);
        assert_eq!(read, expected, "{json}");
    }
}
