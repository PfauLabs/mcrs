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

    let cases: [(&str, usize, &[&str], Option<&str>); 6] = [
        ("gamemode creativ", 16, &["...", "de creativ"], None),
        ("gamemode creativ", 9, &["gamemode "], Some("creativ")),
        ("0123456789", 10, &["0123456789"], None),
        ("say hi", 0, &[], Some("say hi")),
        (
            "\u{1f600}\u{1f600}abcdefgh",
            16,
            &["...", "\u{1f600}abcdefgh"],
            None,
        ),
        (
            "\u{1f600}\u{1f600}abcdefgh x",
            16,
            &["...", "\u{1f600}abcdefgh"],
            Some(" x"),
        ),
    ];
    for (input, position, parts, rest) in cases {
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
        assert_eq!(context, Some(expected), "{input} at {position}");
    }
}

fn red_line(text: Text) -> Text {
    Text::text("").add_child(text).color(Color::RED)
}
