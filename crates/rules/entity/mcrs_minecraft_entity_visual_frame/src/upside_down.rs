use mcrs_minecraft_entity_value::CustomName;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::TextContent;

const UPSIDE_DOWN_NAMES: [&str; 2] = ["Dinnerbone", "Grumm"];

#[must_use]
pub fn is_upside_down(name: Option<&CustomName>) -> bool {
    name.and_then(|name| name.0.as_ref()).is_some_and(|name| {
        UPSIDE_DOWN_NAMES
            .iter()
            .any(|plain| after_plain_text(name, plain) == Some(""))
    })
}

fn after_plain_text<'a>(text: &Text<Named>, expected: &'a str) -> Option<&'a str> {
    let rest = match &text.content {
        TextContent::Text { text } => expected.strip_prefix(text.as_ref())?,
        _ => expected,
    };
    text.extra
        .iter()
        .try_fold(rest, |rest, child| after_plain_text(child, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plain_text_of_the_custom_name_turns_an_entity_upside_down() {
        let cases = [
            (Text::plain("Grumm"), true),
            (Text::plain("Dinner") + "bone", true),
            (Text::plain("") + "Dinnerbone", true),
            (Text::plain("dinnerbone"), false),
            (Text::plain("Dinner"), false),
            (Text::plain("Dinnerbone") + "s", false),
        ];
        for (name, expected) in cases {
            let name = CustomName(Some(name));
            assert_eq!(is_upside_down(Some(&name)), expected, "{name:?}");
        }
        assert!(!is_upside_down(Some(&CustomName(None))));
        assert!(!is_upside_down(None));
    }
}
