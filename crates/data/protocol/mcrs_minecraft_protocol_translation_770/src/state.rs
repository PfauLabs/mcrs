use alloc::collections::BTreeMap;
use alloc::vec::Vec;

#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) entities: BTreeMap<i32, Tracked>,
}

#[derive(Clone, Debug)]
pub(crate) enum Tracked {
    ItemFrame,
    Painting,
    HappyGhast(Ghast),
}

#[derive(Clone, Debug)]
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
    pub fn leave_game(&mut self) {
        self.entities.clear();
    }

    pub fn level_end(&mut self) {
        self.entities.clear();
    }
}
