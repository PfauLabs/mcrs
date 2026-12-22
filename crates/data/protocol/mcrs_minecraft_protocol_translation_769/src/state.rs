use alloc::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) mounts: BTreeMap<i32, Mount>,
    pub(crate) carts: BTreeMap<i32, i32>,
    pub(crate) orb: Option<HeldOrb>,
    pub(crate) cursor: Cursor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Cursor {
    #[default]
    Certain,
    Uncertain,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Mount {
    pub(crate) flags: u8,
    pub(crate) saddled: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HeldOrb {
    pub(crate) entity: i32,
    pub(crate) position: [u8; 24],
}

impl State {
    pub(crate) fn forget(&mut self, entity: i32) {
        self.mounts.remove(&entity);
        self.carts.remove(&entity);
        if self.orb.is_some_and(|orb| orb.entity == entity) {
            self.orb = None;
        }
    }

    pub fn forget_entities(&mut self) {
        self.mounts.clear();
        self.carts.clear();
        self.orb = None;
    }

    pub fn leave_game(&mut self) {
        self.forget_entities();
        self.cursor = Cursor::Certain;
    }
}
