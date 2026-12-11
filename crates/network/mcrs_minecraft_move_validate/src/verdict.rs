use mcrs_minecraft_move_report::Serverbound;

use crate::{Disconnect, Reports};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Pass(Checked),
    Disconnect(Disconnect),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Checked {
    pub packet: Serverbound,
    pub reports: Reports,
}
