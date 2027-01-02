use mcrs_minecraft_nbt::{Compound, Tag};
use mcrs_minecraft_nbt_serde::encode_wire;
use mcrs_minecraft_text::{DataSource, HoverEvent, Text, TextContent};
use mcrs_minecraft_wire::Decode;

const DEPTH: usize = 200;

fn map(entries: impl IntoIterator<Item = (&'static str, Tag)>) -> Tag {
    let compound: Compound = entries
        .into_iter()
        .map(|(key, tag)| (key.to_owned(), tag))
        .collect();
    Tag::Compound(compound)
}

fn string(text: &str) -> Tag {
    Tag::from(text.to_owned())
}

type Nest<T> = fn(T) -> T;

#[test]
fn a_text_nested_to_depth_200_decodes_to_the_text_built_in_code() {
    let rows: [(&str, Nest<Tag>, Nest<Text>); 2] = [
        (
            "hover_event",
            |value| {
                let hover = map([("action", string("show_text")), ("value", value)]);
                map([("text", string("a")), ("hover_event", hover)])
            },
            |value| {
                let mut text = Text::plain("a");
                text.style.hover_event = Some(HoverEvent::ShowText { value });
                text
            },
        ),
        (
            "extra",
            |child| {
                let extra = Tag::from(vec![child]);
                map([("text", string("a")), ("extra", extra)])
            },
            |child| Text::plain("a") + child,
        ),
    ];
    for (key, nest_tag, nest_text) in rows {
        let tag = (0..DEPTH).fold(string("bottom"), |tag, _| nest_tag(tag));
        let built = (0..DEPTH).fold(Text::plain("bottom"), |text, _| nest_text(text));
        let mut bytes = Vec::new();
        encode_wire(&tag, &mut bytes).unwrap();
        let read = Text::decode(&mut bytes.as_slice()).unwrap();
        assert!(read == built, "{key}");
    }
}

#[test]
fn a_separator_that_two_kinds_can_take_is_read_one_time() {
    const DEPTH: usize = 60;
    let level = |separator, faulty: bool| {
        let bold = faulty.then(|| ("bold", string("bad")));
        let fields = [
            ("selector", string("@p")),
            ("separator", separator),
            ("nbt", string("a")),
            ("entity", string("b")),
        ];
        map(fields.into_iter().chain(bold))
    };
    let entity = DataSource::Entity { entity: "b".into() };
    let mut above_the_fault = Text::default();
    above_the_fault.content = TextContent::Nbt {
        nbt: "a".into(),
        interpret: false,
        plain: false,
        separator: None,
        source: entity,
    };
    let rows: [(&str, fn(usize) -> bool, Option<Text>); 2] = [
        ("each text", |_| true, None),
        (
            "the innermost text",
            |level| level == 0,
            Some((2..DEPTH).fold(above_the_fault, |separator, _| {
                let mut text = Text::default();
                text.content = TextContent::EntityNames {
                    selector: "@p".into(),
                    separator: Some(separator),
                };
                text
            })),
        ),
    ];
    for (at, faulty, expected) in rows {
        let tag = (0..DEPTH).fold(string("bottom"), |tag, at| level(tag, faulty(at)));
        let mut bytes = Vec::new();
        encode_wire(&tag, &mut bytes).unwrap();
        let read = Text::decode(&mut bytes.as_slice()).ok();
        assert!(read == expected, "a fault in {at}");
    }
}
