use alloc::collections::BTreeMap;
use alloc::vec::Vec;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) ghasts: BTreeMap<i32, Ghast>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ghast {
    pub(crate) baby: bool,
    pub(crate) scale: f64,
    pub(crate) modifiers: Vec<u8>,
}

impl Default for Ghast {
    fn default() -> Self {
        Self {
            baby: false,
            scale: 1.0,
            modifiers: Vec::from([0]),
        }
    }
}

impl Ghast {
    pub(crate) fn shown_scale(&self) -> f64 {
        if self.baby {
            self.scale * 0.2375
        } else {
            self.scale
        }
    }
}

impl State {
    pub fn forget_entities(&mut self) {
        self.ghasts.clear();
    }
}
