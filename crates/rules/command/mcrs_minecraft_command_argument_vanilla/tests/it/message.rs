use crate::{GUEST, OP, read};
use mcrs_command_syntax::{ErrorKind, SyntaxError};
use mcrs_minecraft_command::{NoLookup, Source};
use mcrs_minecraft_command_argument_vanilla::{
    EntityError, MessageArgument, MessageError, MessagePart,
};
use mcrs_minecraft_selector::SelectorError;

#[derive(Debug, PartialEq)]
enum Part {
    Text(&'static str),
    Selector,
}

fn parts(input: &'static str, source: &Source<'static, NoLookup>) -> Vec<Part> {
    let (message, end) = read(&MessageArgument, input, source);
    let message = message.expect("the message parses");
    assert_eq!(
        end,
        input.len(),
        "{input}: the message takes the rest of the line"
    );
    assert_eq!(message.text(), input);
    let mut parts = Vec::new();
    message
        .parts(source, |part| {
            parts.push(match part {
                MessagePart::Text(text) => Part::Text(text),
                MessagePart::Selector(_) => Part::Selector,
            });
        })
        .expect("a parsed message has valid selector parts");
    parts
}

#[test]
fn cmd_say_004_a_message_reads_selector_parts_only_with_the_selector_permission() {
    use Part::{Selector, Text};
    let cases: [(&str, &Source<'static, NoLookup>, &[Part]); 7] = [
        ("hi there", &OP, &[Text("hi there")]),
        (
            "mail@example.com",
            &OP,
            &[Text("mail"), Selector, Text("xample.com")],
        ),
        ("a @x b", &OP, &[Text("a @x b")]),
        ("a @", &OP, &[Text("a @")]),
        ("@a", &OP, &[Selector]),
        ("x @e[ y", &GUEST, &[Text("x @e[ y")]),
        ("hi @s", &GUEST, &[Text("hi @s")]),
    ];
    for (input, source, expected) in cases {
        assert_eq!(parts(input, source), expected, "{input}");
    }
}

#[test]
fn cmd_say_003_the_length_limit_counts_utf16_code_units_and_has_no_position() {
    let accepted = ["a".repeat(256), "é".repeat(256), "\u{1f600}".repeat(128)];
    for input in &accepted {
        assert!(read(&MessageArgument, input, &OP).0.is_ok(), "{input}");
    }
    for (input, length) in [("a".repeat(257), 257), ("\u{1f600}".repeat(129), 258)] {
        let error = read(&MessageArgument, &input, &OP).0.map(drop);
        assert_eq!(
            error,
            Err(SyntaxError::unplaced(MessageError::TooLong { length })),
            "{length}"
        );
    }
}

#[test]
fn cmd_say_004_a_selector_error_other_than_a_missing_or_unknown_kind_fails_the_parse() {
    let (error, _) = read(&MessageArgument, "a @e[ b", &OP);
    let Err(SyntaxError {
        kind: ErrorKind::Argument(MessageError::Entity(error)),
        position: Some(_),
    }) = error.map(drop)
    else {
        panic!("an unterminated selector fails the parse");
    };
    assert!(
        matches!(
            error,
            EntityError::Selector(SelectorError::OptionsUnknown(_))
        ),
        "{error:?}"
    );
}
