use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Display;
use core::fmt::Write;

use mcrs_minecraft_nbt::{CompoundRef, TagRef};

use crate::java_number::write_java_number;
use crate::text;

pub(crate) const FOLD: &str = "<...>";

pub fn write<'t>(tag: impl Into<TagRef<'t>>) -> String {
    let mut out = String::new();
    write_tag(tag.into(), &mut out);
    out
}

pub fn write_compound<'t>(compound: impl Into<CompoundRef<'t>>) -> String {
    write(TagRef::Compound(compound.into()))
}

pub(crate) fn write_tag(tag: TagRef<'_>, out: &mut String) {
    match tag {
        TagRef::End => out.push_str("END"),
        TagRef::Byte(v) => _ = write!(out, "{v}b"),
        TagRef::Short(v) => _ = write!(out, "{v}s"),
        TagRef::Int(v) => _ = write!(out, "{v}"),
        TagRef::Long(v) => _ = write!(out, "{v}L"),
        TagRef::Float(v) => _ = write_java_number(out, v).and_then(|()| out.write_char('f')),
        TagRef::Double(v) => _ = write_java_number(out, v).and_then(|()| out.write_char('d')),
        TagRef::String(v) => quote_and_escape(&v.as_str(), out),
        TagRef::ByteArray(v) => {
            write_array(
                'B',
                v.iter().map(|byte| *byte as i8),
                "B",
                "",
                usize::MAX,
                out,
            );
        }
        TagRef::IntArray(v) => write_array('I', v.iter(), "", "", usize::MAX, out),
        TagRef::LongArray(v) => write_array('L', v.iter(), "L", "", usize::MAX, out),
        TagRef::List(v) => {
            out.push('[');
            for (i, tag) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_tag(tag, out);
            }
            out.push(']');
        }
        TagRef::Compound(v) => {
            let mut entries: Vec<(Cow<'_, str>, TagRef<'_>)> =
                v.iter().map(|(key, value)| (key.as_str(), value)).collect();
            entries.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            out.push('{');
            for (i, (key, value)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if is_unquoted_key(&key) {
                    out.push_str(&key);
                } else {
                    quote_and_escape(&key, out);
                }
                out.push(':');
                write_tag(value, out);
            }
            out.push('}');
        }
    }
}

fn is_unquoted_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '.' || first == '_')
        && chars.all(text::is_unquoted)
        && !key.eq_ignore_ascii_case("true")
        && !key.eq_ignore_ascii_case("false")
}

pub(crate) fn quote_and_escape(input: &str, out: &mut String) {
    let quote = match input.chars().find(|c| matches!(c, '"' | '\'')) {
        Some('"') => '\'',
        _ => '"',
    };
    out.push(quote);
    for c in input.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' | '\'' => {
                if quote == c {
                    out.push('\\');
                }
                out.push(c);
            }
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if c < ' ' => _ = write!(out, "\\x{:02X}", c as u32),
            _ => out.push(c),
        }
    }
    out.push(quote);
}

pub(crate) fn write_array<T: Display>(
    letter: char,
    elements: impl ExactSizeIterator<Item = T>,
    suffix: &str,
    gap: &str,
    shown: usize,
    out: &mut String,
) {
    let folded = elements.len() > shown;
    let _ = write!(out, "[{letter};");
    for (index, element) in elements.take(shown).enumerate() {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(out, "{gap}{element}{suffix}");
    }
    if folded {
        let _ = write!(out, ",{FOLD}");
    }
    out.push(']');
}
