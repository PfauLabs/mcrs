use mcrs_minecraft_font::{Span, Wrap, row_texts, text_spans, wrap};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_text::{Color, NamedColor, Style};

use crate::corpus::{corpus_font, corpus_language};

#[test]
fn a_translation_takes_the_colour_of_its_component_and_its_arguments_keep_theirs() {
    let text = Text::translate(
        "chat.type.text",
        vec![
            Text::from("Alex").styled(Style::new().color(Color::Named(NamedColor::Gold))),
            Text::plain("hi"),
        ],
    )
    .styled(Style::new().color(Color::GRAY));
    let spans = text_spans(&text, corpus_language().unwrap(), 0xFFFF_FFFF);
    assert_eq!(
        spans,
        [
            Span::new("<", 0xFFAA_AAAA),
            Span::new("Alex", 0xFFFF_AA00),
            Span::new("> ", 0xFFAA_AAAA),
            Span::new("hi", 0xFFAA_AAAA),
        ]
    );
}

#[test]
fn a_text_wraps_at_the_last_space_that_fits_or_inside_a_word_too_wide() {
    let font = corpus_font().unwrap();
    let cases: [(Wrap, &str, &str, &[&str]); 6] = [
        (
            Wrap::ChatLog,
            "aaaa aaaa ",
            "aaaa aaaa aaaa",
            &["aaaa aaaa ", " aaaa"],
        ),
        (Wrap::Tooltip, "aaaa aaaa", "", &[]),
        (
            Wrap::Tooltip,
            "aaaa aaaa",
            "aaaa aaaa aaaa",
            &["aaaa aaaa", "aaaa"],
        ),
        (Wrap::Tooltip, "aaaa aaaa", "a\nb", &["a", "b"]),
        (Wrap::Tooltip, "aaaa aaaa", "a\n", &["a", ""]),
        (Wrap::Tooltip, "aaaaa", "aaaaaaaa", &["aaaaa", "aaa"]),
    ];
    for (style, fits, text, lines) in cases {
        let width = font.width(&[Span::new(fits, 0)]);
        let mut rows = Vec::new();
        wrap(
            &[Span::new(text, 0xFFFF_FFFF)],
            width,
            style,
            font,
            &mut rows,
        );
        assert_eq!(row_texts(&rows), lines, "{text:?} in {fits:?}");
    }
}
