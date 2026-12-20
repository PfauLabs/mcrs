use alloc::vec::Vec;

use mcrs_minecraft_random::zoom::FiddleCache;

#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) jukebox_windows: Vec<i32>,
    pub(crate) fiddles: FiddleCache,
    pub(crate) held: Vec<u8>,
}
