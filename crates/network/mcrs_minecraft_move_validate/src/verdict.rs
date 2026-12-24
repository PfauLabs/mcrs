use mcrs_minecraft_move_report::Serverbound;

use crate::Disconnect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Pass(Serverbound),
    Disconnect(Disconnect),
}
