use mcrs_command_syntax::{Span, SyntaxError};
use mcrs_minecraft_command::error_feedback;
use mcrs_minecraft_command_argument::KeywordError;
use mcrs_minecraft_command_argument_vanilla::ArgumentError;
use mcrs_minecraft_command_coordinate::CoordinatesError;
use mcrs_minecraft_text::{Color, IntoText, Text};

#[test]
fn an_error_shows_the_ten_characters_before_it() {
    let input = "gamemode creativ";
    let error = SyntaxError::argument(
        ArgumentError::Keyword(KeywordError::GameModeInvalid(Span::new(9, 16))),
        16,
    );
    let (message, _) = error_feedback(input, &error);
    assert_eq!(
        message,
        red_line(Text::translate(
            "argument.gamemode.invalid",
            vec!["creativ".into()]
        ))
    );

    let cases: [(&str, &str, usize, &[&str], Option<&str>); 8] = [
        ("cut", "gamemode creativ", 16, &["...", "de creativ"], None),
        (
            "rest",
            "gamemode creativ",
            9,
            &["gamemode "],
            Some("creativ"),
        ),
        ("ten units", "0123456789", 10, &["0123456789"], None),
        ("start", "say hi", 0, &[], Some("say hi")),
        (
            "utf-16 units",
            "\u{1f600}\u{1f600}abcdefgh",
            16,
            &["...", "\u{1f600}abcdefgh"],
            None,
        ),
        (
            "utf-16 units with a rest",
            "\u{1f600}\u{1f600}abcdefgh x",
            16,
            &["...", "\u{1f600}abcdefgh"],
            Some(" x"),
        ),
        (
            "CMDP-EXEC-003, CMDP-DEV-004: p - 10 is a low surrogate",
            "gamemode survival @s[name=\"\u{1f600}\u{1f600}\u{1f600}\u{1f600}a\"]x",
            46,
            &["...", "\u{1f600}\u{1f600}\u{1f600}a\"]"],
            Some("x"),
        ),
        (
            "CMDP-EXEC-003, CMDP-DEV-004: p is a low surrogate",
            "say \u{1f600}x",
            6,
            &["say \u{1f600}"],
            Some("x"),
        ),
    ];
    for (case, input, position, parts, rest) in cases {
        let error = SyntaxError::argument(
            ArgumentError::Coordinates(CoordinatesError::PosMixed),
            position,
        );
        let (_, context) = error_feedback(input, &error);
        let mut expected = Text::text("");
        for part in parts {
            expected = expected.add_child(*part);
        }
        if let Some(rest) = rest {
            expected = expected.add_child(rest.color(Color::RED).underlined());
        }
        let expected = red_line(
            expected
                .add_child(
                    Text::translate("command.context.here", vec![])
                        .color(Color::RED)
                        .italic(),
                )
                .color(Color::GRAY)
                .on_click_suggest_command(format!("/{input}")),
        );
        assert_eq!(context, Some(expected), "{case}: {input} at {position}");
    }
}

fn red_line(text: Text) -> Text {
    Text::text("").add_child(text).color(Color::RED)
}
