use crate::layout::Layouts;
use crate::layout_771::LAYOUTS_771;
use crate::layout_772::LAYOUTS_772;
use crate::layout_773::LAYOUTS_773;
use crate::layout_774::LAYOUTS_774;
use crate::layout_775::LAYOUTS_775;
use crate::layout_776::LAYOUTS_776;
use crate::layout_777::LAYOUTS_777;
use crate::layout_778::LAYOUTS_778;

#[must_use]
pub fn layouts(protocol: i32) -> Option<&'static Layouts> {
    [
        &LAYOUTS_771,
        &LAYOUTS_772,
        &LAYOUTS_773,
        &LAYOUTS_774,
        &LAYOUTS_775,
        &LAYOUTS_776,
        &LAYOUTS_777,
        &LAYOUTS_778,
    ]
    .into_iter()
    .find(|layouts| layouts.protocol == protocol)
}
