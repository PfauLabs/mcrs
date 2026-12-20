use mcrs_minecraft_text::{Text, TextContent, TranslateArg};
use std::borrow::Cow;

const PREFIX: &str = "Internal Exception: ";
const PLACEHOLDER: &str = "<decode error>";

pub fn redact_decode_error(mut reason: Text) -> Text {
    if let TextContent::Translate { with, .. } = &mut reason.content {
        for argument in with {
            if let TranslateArg::Text(text) = argument
                && let TextContent::Text { text: plain } = &mut text.content
                && let Some(redacted) = redacted(plain)
            {
                *plain = Cow::Owned(redacted);
            }
        }
    }
    reason
}

fn redacted(message: &str) -> Option<String> {
    let mut rest = message.strip_prefix(PREFIX)?;
    let mut named_class = false;
    while let Some((head, tail)) = rest.split_once(": ")
        && head.contains('.')
        && head.split('.').all(is_identifier)
    {
        rest = tail;
        named_class = true;
    }
    named_class.then(|| format!("{PREFIX}{PLACEHOLDER}: {}", without_packet_class(rest)))
}

fn without_packet_class(rest: &str) -> Cow<'_, str> {
    let Some(after) = rest.strip_prefix("Packet ") else {
        return Cow::Borrowed(rest);
    };
    match after.split_once(" (").and_then(|(id, tail)| {
        tail.split_once(") ")
            .filter(|(class, _)| is_identifier(class))
            .map(|(_, more)| (id, more))
    }) {
        Some((id, more)) => Cow::Owned(format!("Packet {id} {more}")),
        None => Cow::Borrowed(rest),
    }
}

fn is_identifier(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '$'))
}
