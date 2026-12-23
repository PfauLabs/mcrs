use alloc::vec::Vec;

use mcrs_minecraft_protocol_translation_rules::HiddenWindows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Anger {
    pub(crate) entity: i32,
    pub(crate) index: u8,
    pub(crate) end: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) game_time: i64,
    pub(crate) angers: Vec<Anger>,
    pub(crate) hidden_mount_screen: HiddenWindows,
    pub(crate) held_registry_data: Vec<u8>,
    pub(crate) closer_water_fog: Vec<i32>,
    pub(crate) underwater_music: Vec<i32>,
}

impl State {
    pub fn level_end(&mut self) {
        self.angers.clear();
    }

    pub fn leave_game(&mut self) {
        self.game_time = 0;
        self.hidden_mount_screen.clear();
    }
}
