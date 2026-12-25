use alloc::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) mounts: BTreeMap<i32, Mount>,
    pub(crate) carts: BTreeMap<i32, i32>,
    pub(crate) orb: Option<HeldOrb>,
    pub(crate) uncertain_cursor: Option<i32>,
    pub(crate) places: BTreeMap<i32, [f64; 3]>,
    pub(crate) repeats: BTreeMap<i32, Repeat>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Repeat {
    pub(crate) position: [f64; 3],
    pub(crate) motion: [f64; 3],
    pub(crate) look: [f32; 2],
    pub(crate) on_ground: bool,
    pub(crate) clocks: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mount {
    pub(crate) flags: u8,
    pub(crate) saddled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeldOrb {
    pub(crate) entity: i32,
    pub(crate) position: [u8; 24],
}

impl State {
    pub(crate) fn forget(&mut self, entity: i32) {
        self.mounts.remove(&entity);
        self.carts.remove(&entity);
        self.places.remove(&entity);
        self.repeats.remove(&entity);
        if self.orb.is_some_and(|orb| orb.entity == entity) {
            self.orb = None;
        }
    }

    pub fn forget_entities(&mut self) {
        self.mounts.clear();
        self.carts.clear();
        self.places.clear();
        self.repeats.clear();
        self.orb = None;
    }

    pub fn leave_game(&mut self) {
        self.forget_entities();
        self.uncertain_cursor = None;
    }
}
