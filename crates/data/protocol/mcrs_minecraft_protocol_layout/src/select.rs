use crate::layout::Layouts;
use crate::layout_769::LAYOUTS_769;
use crate::layout_770::LAYOUTS_770;
use crate::layout_771::LAYOUTS_771;
use crate::layout_772::LAYOUTS_772;
use crate::layout_773::LAYOUTS_773;
use crate::layout_774::LAYOUTS_774;
use crate::layout_775::LAYOUTS_775;
use crate::layout_776::LAYOUTS_776;
use crate::layout_777::LAYOUTS_777;
use crate::layout_778::LAYOUTS_778;

const ALL: [&Layouts; 10] = [
    &LAYOUTS_769,
    &LAYOUTS_770,
    &LAYOUTS_771,
    &LAYOUTS_772,
    &LAYOUTS_773,
    &LAYOUTS_774,
    &LAYOUTS_775,
    &LAYOUTS_776,
    &LAYOUTS_777,
    &LAYOUTS_778,
];

#[must_use]
pub const fn layouts(protocol: i32) -> Option<&'static Layouts> {
    let mut rest: &[&'static Layouts] = &ALL;
    while let [first, tail @ ..] = rest {
        if first.protocol == protocol {
            return Some(first);
        }
        rest = tail;
    }
    None
}

#[derive(Clone, Copy, Debug)]
pub struct LayoutPair {
    pub older: &'static Layouts,
    pub newer: &'static Layouts,
}

impl LayoutPair {
    #[must_use]
    pub const fn above(older: i32) -> Option<Self> {
        match (layouts(older), layouts(older + 1)) {
            (Some(older), Some(newer)) => Some(Self { older, newer }),
            _ => None,
        }
    }
}
