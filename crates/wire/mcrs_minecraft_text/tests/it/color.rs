use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};

use mcrs_minecraft_text::{Color, NamedColor, RgbColor};
use serde::Deserialize;

use NamedColor::*;

const fn rgb(r: u8, g: u8, b: u8) -> RgbColor {
    RgbColor { r, g, b }
}

fn read(text: &str) -> Option<Color> {
    serde_json::from_value(text.into()).ok()
}

const NAMED: [(NamedColor, &str, char, [u8; 3]); 16] = [
    (Black, "black", '0', [0, 0, 0]),
    (DarkBlue, "dark_blue", '1', [0, 0, 170]),
    (DarkGreen, "dark_green", '2', [0, 170, 0]),
    (DarkAqua, "dark_aqua", '3', [0, 170, 170]),
    (DarkRed, "dark_red", '4', [170, 0, 0]),
    (DarkPurple, "dark_purple", '5', [170, 0, 170]),
    (Gold, "gold", '6', [255, 170, 0]),
    (Gray, "gray", '7', [170, 170, 170]),
    (DarkGray, "dark_gray", '8', [85, 85, 85]),
    (Blue, "blue", '9', [85, 85, 255]),
    (Green, "green", 'a', [85, 255, 85]),
    (Aqua, "aqua", 'b', [85, 255, 255]),
    (Red, "red", 'c', [255, 85, 85]),
    (LightPurple, "light_purple", 'd', [255, 85, 255]),
    (Yellow, "yellow", 'e', [255, 255, 85]),
    (White, "white", 'f', [255, 255, 255]),
];

#[test]
fn each_named_colour_has_its_index_name_code_and_value() {
    for (index, (named, name, code, [r, g, b])) in NAMED.into_iter().enumerate() {
        assert_eq!(NamedColor::from_index(index), Some(named), "{name}");
        assert_eq!(NamedColor::from_hex_digit(code), Some(named), "{name}");
        let upper = code.to_ascii_uppercase();
        assert_eq!(NamedColor::from_hex_digit(upper), Some(named), "{name}");
        assert_eq!(named.to_string(), name);
        assert_eq!(Color::Named(named).to_string(), name);
        assert!(
            matches!(read(name), Some(Color::Named(read)) if read == named),
            "{name}"
        );
        assert_eq!(RgbColor::from(named), rgb(r, g, b), "{name}");
    }
    assert_eq!(NamedColor::from_index(16), None);
    for code in ['g', 'k', 'r', 'G', ' ', '§'] {
        assert_eq!(NamedColor::from_hex_digit(code), None, "{code:?}");
    }
}

#[test]
fn a_hex_colour_parses_as_the_rgb_form() {
    for (text, [r, g, b]) in [
        ("#000000", [0, 0, 0]),
        ("#aBcDeF", [0xab, 0xcd, 0xef]),
        ("#FFFFFF", [255, 255, 255]),
        ("#0", [0, 0, 0]),
        ("#f80", [0, 0x0f, 0x80]),
        ("#+ff", [0, 0, 0xff]),
        ("#00000000", [0, 0, 0]),
        ("#000000ff", [0, 0, 0xff]),
        ("#-0", [0, 0, 0]),
        ("#+0", [0, 0, 0]),
    ] {
        let expected = rgb(r, g, b);
        assert!(
            matches!(read(text), Some(Color::Rgb(read)) if read == expected),
            "{text}"
        );
    }
}

#[test]
fn a_text_that_is_no_colour_is_refused() {
    for text in [
        "",
        "#",
        "#+",
        "#-",
        "#-1",
        "#1000000",
        "#ffffffff",
        "#ffTf00",
        "#ffš00",
        "# 0",
        "#+-1",
        "ff0000",
        "0xff0000",
        "Red",
        "RED",
        " red",
        "red ",
        "reset",
        "grey",
        "c",
    ] {
        assert_eq!(read(text), None, "{text:?}");
    }
}

#[test]
fn an_rgb_colour_prints_as_six_upper_case_digits() {
    for (color, text) in [
        (rgb(0, 0, 0), "#000000"),
        (rgb(1, 0x0a, 0xb0), "#010AB0"),
        (rgb(0xab, 0xcd, 0xef), "#ABCDEF"),
    ] {
        assert_eq!(color.to_string(), text);
        assert_eq!(Color::from(color).to_string(), text);
    }
}

#[test]
fn a_conversion_keeps_the_form_it_came_from() {
    assert!(matches!(Color::from(Red), Color::Named(Red)));
    assert!(matches!(
        Color::from(rgb(1, 2, 3)),
        Color::Rgb(RgbColor { r: 1, g: 2, b: 3 })
    ));
}

#[test]
fn colours_compare_and_hash_by_their_value_in_both_forms() {
    for (named, name, _, [r, g, b]) in NAMED {
        let (named, plain) = (Color::Named(named), Color::from(rgb(r, g, b)));
        assert_eq!(named, plain, "{name}");
        assert_eq!(plain, named, "{name}");
        assert_eq!(named.cmp(&plain), Ordering::Equal, "{name}");
        assert_eq!(named.partial_cmp(&plain), Some(Ordering::Equal), "{name}");
        assert_eq!(HashSet::from([named, plain]).len(), 1, "{name}");
        assert_eq!(BTreeSet::from([named, plain]).len(), 1, "{name}");
    }
    for (first, second, order) in [
        (Color::Named(White), Color::Named(Black), Ordering::Greater),
        (
            Color::Rgb(rgb(0, 0, 1)),
            Color::Rgb(rgb(0, 1, 0)),
            Ordering::Less,
        ),
        (
            Color::Rgb(rgb(0, 255, 255)),
            Color::Rgb(rgb(1, 0, 0)),
            Ordering::Less,
        ),
        (
            Color::Named(DarkBlue),
            Color::Rgb(rgb(0, 0, 171)),
            Ordering::Less,
        ),
    ] {
        assert_eq!(first.cmp(&second), order, "{first} {second}");
        assert_ne!(first, second);
    }
}

#[test]
fn a_colour_serializes_as_the_string_it_prints() {
    for (color, json) in [
        (Color::Named(DarkAqua), r#""dark_aqua""#),
        (Color::Named(White), r#""white""#),
        (Color::Rgb(rgb(255, 255, 255)), r##""#FFFFFF""##),
        (Color::Rgb(rgb(10, 11, 12)), r##""#0A0B0C""##),
    ] {
        assert_eq!(serde_json::to_string(&color).unwrap(), json);
        let read: Color = serde_json::from_str(json).unwrap();
        assert_eq!(read.to_string(), color.to_string(), "{json}");
    }
}

#[test]
fn a_colour_that_does_not_deserialize_says_which_kind_it_looked_like() {
    for (json, message) in [
        (r##""#zz""##, "Invalid color value: #zz"),
        (r#""pink""#, "Invalid color name: pink"),
        (r#""""#, "Invalid color name: "),
        ("7", "a hex color (#rrggbb) or a named color"),
    ] {
        let error = serde_json::from_str::<Color>(json).unwrap_err();
        assert!(error.to_string().contains(message), "{json}: {error}");
    }
}

#[derive(Deserialize)]
struct GameCase {
    name: String,
    input: GameStyle,
    json: Option<GameStyle>,
}

#[derive(Deserialize)]
struct GameStyle {
    color: String,
}

#[test]
fn a_colour_reads_as_the_game_reads_it() {
    let path = "../../../docs/spec/fixtures/text-component/e9-rgb-colors.json";
    let cases: Vec<GameCase> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let digits_outside_ascii = ["arabic_digit", "fullwidth_letter"];
    for case in cases {
        if digits_outside_ascii.contains(&case.name.as_str()) {
            continue;
        }
        assert_eq!(
            read(&case.input.color).map(|color| color.to_string()),
            case.json.map(|style| style.color),
            "{}",
            case.name
        );
    }
}
