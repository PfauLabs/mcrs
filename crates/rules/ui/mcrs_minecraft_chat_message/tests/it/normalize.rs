use mcrs_minecraft_chat_message::normalize;

#[test]
fn normalization_trims_and_collapses_whitespace() {
    let long = "a".repeat(300);
    let accented = "\u{e9}".repeat(300);
    let emoji = "\u{1f600}".repeat(300);
    for (input, sent) in [
        ("  a   b  ", "a b".to_owned()),
        ("a\tb\u{3000}c", "a b c".to_owned()),
        ("a\u{a0} b", "a  b".to_owned()),
        ("\u{a0}hi\u{a0}", "hi".to_owned()),
        ("\u{1}a\u{1f}", "a".to_owned()),
        (long.as_str(), "a".repeat(256)),
        (accented.as_str(), "\u{e9}".repeat(256)),
        (emoji.as_str(), "\u{1f600}".repeat(256)),
    ] {
        let mut out = String::new();
        normalize(input, &mut out);
        assert_eq!(out, sent, "{input:?}");
    }
}
