use alloc::string::String;
use core::iter::repeat_n;
use mcrs_minecraft_snbt::is_whitespace;

pub fn normalize(input: &str, out: &mut String) {
    out.clear();
    let trimmed = input.trim_matches(|c: char| c <= '\u{20}');
    let mut free = MAX_INPUT;
    let mut spaces = 0_usize;
    let mut in_whitespace = false;
    for c in trimmed.chars() {
        if is_whitespace(c) {
            spaces = spaces.saturating_add(usize::from(!in_whitespace));
            in_whitespace = true;
            continue;
        }
        in_whitespace = false;
        if c == '\u{a0}' {
            spaces = spaces.saturating_add(1);
            continue;
        }
        if out.is_empty() {
            spaces = 0;
        }
        out.extend(repeat_n(' ', spaces).chain([c]).take(free));
        free = free.saturating_sub(spaces).saturating_sub(1);
        spaces = 0;
    }
}

pub const MAX_INPUT: usize = 256;
