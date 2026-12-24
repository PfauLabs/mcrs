use mcrs_minecraft_move_report::Serverbound;

use crate::check_serverbound::check_serverbound;
use crate::{Disconnect, Verdict};

#[derive(Clone, Debug, Default)]
pub struct MoveGuard {
    moved: bool,
    positioned: bool,
}

impl MoveGuard {
    pub fn check(&mut self, id: i32, body: &[u8]) -> Verdict {
        match check_serverbound(id, body) {
            Ok(packet) => self.serverbound(&packet),
            Err(refused) => Verdict::Disconnect(refused),
        }
    }

    fn serverbound(&mut self, packet: &Serverbound) -> Verdict {
        match packet {
            Serverbound::Move(player_move) => {
                let position = player_move.position.is_some();
                if position && self.positioned {
                    return Verdict::Disconnect(Disconnect::InvalidPlayerMovement);
                }
                if self.moved {
                    return Verdict::Drop;
                }
                self.moved = true;
                self.positioned = position;
            }
            Serverbound::ClientTickEnd => *self = Self::default(),
            Serverbound::Other => {}
        }
        Verdict::Forward
    }
}
