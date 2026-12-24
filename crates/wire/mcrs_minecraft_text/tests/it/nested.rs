use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::encode_wire;
use mcrs_minecraft_text::{HoverEvent, Text};
use mcrs_minecraft_wire::Decode;

const DEPTH: usize = 200;

fn map(entries: impl IntoIterator<Item = (&'static str, NbtTag)>) -> NbtTag {
    let child_tags = entries
        .into_iter()
        .map(|(key, tag)| (key.to_owned(), tag))
        .collect();
    NbtTag::Compound(NbtCompound { child_tags })
}

fn string(text: &str) -> NbtTag {
    NbtTag::String(text.to_owned())
}

type Nest<T> = fn(T) -> T;

#[test]
fn a_text_nested_to_depth_200_decodes_to_the_text_built_in_code() {
    let rows: [(&str, Nest<NbtTag>, Nest<Text>); 2] = [
        (
            "hover_event",
            |value| {
                let hover = map([("action", string("show_text")), ("value", value)]);
                map([("text", string("a")), ("hover_event", hover)])
            },
            |value| {
                let mut text = Text::text("a");
                text.style.hover_event = Some(HoverEvent::ShowText { value });
                text
            },
        ),
        (
            "extra",
            |child| {
                let extra = NbtTag::List(vec![child]);
                map([("text", string("a")), ("extra", extra)])
            },
            |child| Text::text("a") + child,
        ),
    ];
    for (key, nest_tag, nest_text) in rows {
        let tag = (0..DEPTH).fold(string("bottom"), |tag, _| nest_tag(tag));
        let built = (0..DEPTH).fold(Text::text("bottom"), |text, _| nest_text(text));
        let mut bytes = Vec::new();
        encode_wire(&tag, &mut bytes).unwrap();
        let read = Text::decode(&mut bytes.as_slice()).unwrap();
        assert!(read == built, "{key}");
    }
}
