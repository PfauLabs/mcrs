use mcrs_command_syntax::{Span, SyntaxError};
use mcrs_minecraft_command::error_feedback;
use mcrs_minecraft_command_argument::KeywordError;
use mcrs_minecraft_command_argument_vanilla::ArgumentError;
use mcrs_minecraft_command_coordinate::CoordinatesError;
use mcrs_minecraft_text::{ClickEvent, Color, Style, Text};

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

    let cases: [(&str, &str, usize, &[&str], Option<&str>); 7] = [
        ("cut", "gamemode creativ", 16, &["...", "de creativ"], None),
        (
            "rest",
            "gamemode creativ",
            9,
            &["gamemode "],
            Some("creativ"),
        ),
        ("ten characters", "0123456789", 10, &["0123456789"], None),
        ("start", "say hi", 0, &[], Some("say hi")),
        (
            "characters",
            "a\u{1f600}bcdefghij",
            14,
            &["...", "\u{1f600}bcdefghij"],
            None,
        ),
        (
            "characters with a rest",
            "a\u{1f600}bcdefghij x",
            14,
            &["...", "\u{1f600}bcdefghij"],
            Some(" x"),
        ),
        (
            "CMDP-EXEC-003, CMDP-DEV-004: a pair is one character",
            "gamemode survival @s[name=\"\u{1f600}\u{1f600}\u{1f600}\u{1f600}a\"]x",
            46,
            &["...", "e=\"\u{1f600}\u{1f600}\u{1f600}\u{1f600}a\"]"],
            Some("x"),
        ),
    ];
    for (case, input, position, parts, rest) in cases {
        let error = SyntaxError::argument(
            ArgumentError::Coordinates(CoordinatesError::PosMixed),
            position,
        );
        let (_, context) = error_feedback(input, &error);
        let mut expected = Text::plain("");
        for part in parts {
            expected = expected.child(*part);
        }
        if let Some(rest) = rest {
            expected = expected
                .child(Text::from(rest).styled(Style::new().color(Color::RED).underlined()));
        }
        let expected = red_line(
            expected
                .child(
                    Text::translate("command.context.here", vec![])
                        .styled(Style::new().color(Color::RED).italic()),
                )
                .styled(
                    Style::new()
                        .color(Color::GRAY)
                        .click(ClickEvent::SuggestCommand {
                            command: format!("/{input}").into(),
                        }),
                ),
        );
        assert_eq!(context, Some(expected), "{case}: {input} at {position}");
    }
}

fn red_line(text: Text) -> Text {
    Text::plain("")
        .child(text)
        .styled(Style::new().color(Color::RED))
}
