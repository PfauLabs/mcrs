use alloc::vec::Vec;

use mcrs_minecraft_protocol_translation_rules::HiddenWindows;

use mcrs_minecraft_random::zoom::FiddleCache;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) jukebox_windows: HiddenWindows,
    pub(crate) fiddles: FiddleCache,
    pub(crate) held: Vec<u8>,
}

impl State {
    pub fn leave_game(&mut self) {
        self.jukebox_windows.clear();
    }
}
