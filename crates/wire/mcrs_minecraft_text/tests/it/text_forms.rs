use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{encode_wire, to_nbt_tag};
use mcrs_minecraft_text::{
    Color, IntoText, NamedColor, RgbColor, ScoreboardValueContent, Text, TextContent,
};
use mcrs_minecraft_wire::Decode;

fn coloured(text: &'static str, color: Color) -> Text {
    let mut value = Text::text(text);
    value.style.color = Some(color);
    value
}

fn map(entries: &[(&str, &str)]) -> NbtTag {
    let child_tags = entries
        .iter()
        .map(|&(key, value)| (key.to_owned(), NbtTag::String(value.to_owned())))
        .collect();
    NbtTag::Compound(NbtCompound { child_tags })
}

fn from_wire(tag: &NbtTag) -> Text {
    let mut bytes = Vec::new();
    encode_wire(tag, &mut bytes).unwrap();
    Text::decode(&mut &bytes[..]).unwrap()
}

#[test]
fn a_string_parses_as_json_and_the_empty_string_as_the_empty_text() {
    for (input, expected) in [
        ("", Text::default()),
        (r#""""#, Text::default()),
        (r#""a""#, Text::text("a")),
        (r#"{"text":"a"}"#, Text::text("a")),
        (
            r#"{"text":"a","color":"red"}"#,
            coloured("a", NamedColor::Red.into()),
        ),
    ] {
        assert_eq!(input.parse::<Text>().unwrap(), expected, "{input:?}");
    }
    for input in ["a", " ", "{}", "{\"text\":\"a\"} x"] {
        assert!(input.parse::<Text>().is_err(), "{input:?}");
    }
}

#[test]
fn a_text_prints_as_compact_json_and_pretty_in_the_alternate_form() {
    for (text, compact, pretty) in [
        (Text::default(), r#""""#, r#""""#),
        (Text::text("a"), r#""a""#, r#""a""#),
        (
            coloured("a", Color::Rgb(RgbColor { r: 1, g: 2, b: 3 })),
            r##"{"text":"a","color":"#010203"}"##,
            "{\n  \"text\": \"a\",\n  \"color\": \"#010203\"\n}",
        ),
    ] {
        assert_eq!(text.to_string(), compact);
        assert_eq!(format!("{text:#}"), pretty);
        assert_eq!(compact.parse::<Text>().unwrap(), text);
    }
}

#[test]
fn a_colour_is_a_string_in_the_nbt_form() {
    for (color, written) in [
        (Color::Named(NamedColor::Gold), "gold"),
        (
            Color::Rgb(RgbColor {
                r: 0x12,
                g: 0xab,
                b: 0x34,
            }),
            "#12AB34",
        ),
    ] {
        let text = coloured("a", color);
        let tag = map(&[("text", "a"), ("color", written)]);
        assert_eq!(to_nbt_tag(&text).unwrap(), tag);
        assert_eq!(from_wire(&tag), text);
    }
}

#[test]
fn every_way_to_add_a_child_appends_it_after_the_others() {
    let children = |names: &[&'static str]| {
        let mut text = Text::text("root");
        text.extra = names.iter().map(|&name| Text::text(name)).collect();
        text
    };
    let added: Text = Text::text("root") + "a" + Text::text("b");
    assert_eq!(added, children(&["a", "b"]));

    let mut assigned = added.clone();
    assigned += "c";
    assert_eq!(assigned, children(&["a", "b", "c"]));

    let chained: Text = assigned.add_child("d");
    assert_eq!(chained, children(&["a", "b", "c", "d"]));

    let from_str: Text = "root".add_child(Text::text("a"));
    assert_eq!(from_str, children(&["a"]));
}

#[test]
fn a_score_names_its_holder_and_its_objective() {
    let mut score = Text::default();
    score.content = TextContent::ScoreboardValue {
        score: ScoreboardValueContent {
            name: "@p".into(),
            objective: "kills".into(),
        },
    };
    let json = r#"{"score":{"name":"@p","objective":"kills"}}"#;
    assert_eq!(score.to_string(), json);
    for input in [
        json,
        r#"{"type":"score","score":{"name":"@p","objective":"kills"}}"#,
        r#"{"score":{"name":"@p","objective":"kills","junk":1}}"#,
    ] {
        assert_eq!(input.parse::<Text>().unwrap(), score, "{input}");
    }
    for input in [
        r#"{"score":{"name":"@p"}}"#,
        r#"{"score":{"objective":"kills"}}"#,
        r#"{"score":{"name":1,"objective":"kills"}}"#,
        r#"{"score":"@p"}"#,
        r#"{"type":"score"}"#,
    ] {
        assert!(input.parse::<Text>().is_err(), "{input}");
    }
}
