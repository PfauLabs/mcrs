use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_motion_state::Age;

pub(crate) const FUSE_INDEX: u8 = 8;
const DEFAULT_FUSE: i32 = 80;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fuse(pub i32);

impl Default for Fuse {
    fn default() -> Self {
        Self(DEFAULT_FUSE)
    }
}

pub(crate) fn burn_fuses(mut fuses: Populated<(Ref<Age>, &mut Fuse)>) {
    for (age, mut fuse) in &mut fuses {
        if ticked(&age) {
            fuse.set_if_neq(Fuse(fuse.0.saturating_sub(1)));
        }
    }
}
