use alloc::string::String;
use core::fmt::Write;

use mcrs_minecraft_nbt::TagRef;

use crate::text;
use crate::write;
use crate::write::FOLD;
use crate::write::quote_and_escape;
use crate::write::write_array;

const FOLDED_LEVEL: usize = 64;
const SHOWN_ELEMENTS: usize = 128;

#[must_use]
pub fn text_form<'t>(tag: impl Into<TagRef<'t>>) -> String {
    let mut out = String::new();
    write_tag(tag.into(), 0, &mut out);
    out
}

fn write_tag(tag: TagRef<'_>, level: usize, out: &mut String) {
    match tag {
        TagRef::ByteArray(v) => {
            write_array(
                'B',
                v.iter().map(|byte| *byte as i8),
                "b",
                " ",
                SHOWN_ELEMENTS,
                out,
            );
        }
        TagRef::IntArray(v) => write_array('I', v.iter(), "", " ", SHOWN_ELEMENTS, out),
        TagRef::LongArray(v) => write_array('L', v.iter(), "L", " ", SHOWN_ELEMENTS, out),
        TagRef::List(v) if v.is_empty() => out.push_str("[]"),
        TagRef::List(_) if level >= FOLDED_LEVEL => _ = write!(out, "[{FOLD}]"),
        TagRef::List(v) => {
            out.push('[');
            for (index, element) in v.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                write_tag(element, level.saturating_add(1), out);
            }
            out.push(']');
        }
        TagRef::Compound(v) if v.is_empty() => out.push_str("{}"),
        TagRef::Compound(_) if level >= FOLDED_LEVEL => _ = write!(out, "{{{FOLD}}}"),
        TagRef::Compound(v) => {
            out.push('{');
            for (index, (key, value)) in v.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                let key = key.as_str();
                if !key.is_empty() && key.chars().all(text::is_unquoted) {
                    out.push_str(&key);
                } else {
                    quote_and_escape(&key, out);
                }
                out.push_str(": ");
                write_tag(value, level.saturating_add(1), out);
            }
            out.push('}');
        }
        _ => write::write_tag(tag, out),
    }
}
