use crate::layout::{HOTBAR, MAIN};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Empty,
    Plain,
    Enchanted,
    Match,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickMode {
    Creative,
    Survival,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickPlan {
    Stay,
    Select(u8),
    Swap { hotbar: u8, from: u16 },
    Create { hotbar: u8, displaced: Option<u16> },
}

#[must_use]
pub fn plan_pick(selected: u8, mode: PickMode, probe: impl Fn(u16) -> Probe) -> PickPlan {
    let found = MAIN.clone().find(|&slot| probe(slot) == Probe::Match);
    match (found, mode) {
        (Some(slot), _) if HOTBAR.contains(&slot) => {
            u8::try_from(slot).map_or(PickPlan::Stay, PickPlan::Select)
        }
        (Some(from), _) => PickPlan::Swap {
            hotbar: suitable_hotbar_slot(selected, &probe),
            from,
        },
        (None, PickMode::Creative) => {
            let hotbar = suitable_hotbar_slot(selected, &probe);
            let displaced = (probe(u16::from(hotbar)) != Probe::Empty)
                .then(|| MAIN.clone().find(|&slot| probe(slot) == Probe::Empty))
                .flatten();
            PickPlan::Create { hotbar, displaced }
        }
        (None, PickMode::Survival) => PickPlan::Stay,
    }
}

fn suitable_hotbar_slot(selected: u8, probe: &impl Fn(u16) -> Probe) -> u8 {
    let last = HOTBAR.end;
    let order = || {
        (0..last)
            .map(move |step| (u16::from(selected) + step) % last)
            .filter_map(|slot| u8::try_from(slot).ok())
    };
    order()
        .find(|&slot| probe(u16::from(slot)) == Probe::Empty)
        .or_else(|| order().find(|&slot| probe(u16::from(slot)) != Probe::Enchanted))
        .unwrap_or(selected)
}
