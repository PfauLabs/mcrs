use mcrs_minecraft_container_click::{Click, Clicked, EntryPress};

use crate::view::View;
use crate::{Menu, Slots};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlannedClick {
    Operations,
    Press { entry: u16, press: EntryPress },
}

pub(crate) fn press<M: Menu<Slot = S::Slot>, S: Slots>(
    view: &View<'_, M, S>,
    click: Click,
) -> Option<PlannedClick> {
    let Clicked::Entry(entry) = click.clicked else {
        return None;
    };
    view.menu
        .is_button(entry)
        .then(|| match click.entry_press() {
            Some(press) => PlannedClick::Press { entry, press },
            None => PlannedClick::Operations,
        })
}
