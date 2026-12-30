use crate::check_serverbound::{Serverbound, check_serverbound};
use crate::{Disconnect, Verdict};

#[derive(Clone, Debug, Default)]
pub struct MoveGuard {
    moved: bool,
    positioned: bool,
}

impl MoveGuard {
    pub fn check(&mut self, id: i32, body: &[u8]) -> Verdict {
        match check_serverbound(id, body) {
            Ok(packet) => self.serverbound(packet),
            Err(refused) => Verdict::Disconnect(refused),
        }
    }

    fn serverbound(&mut self, packet: Serverbound) -> Verdict {
        match packet {
            Serverbound::Move { positioned } => {
                if positioned && self.positioned {
                    return Verdict::Disconnect(Disconnect::InvalidPlayerMovement);
                }
                self.positioned |= positioned;
                if self.moved {
                    return Verdict::Drop;
                }
                self.moved = true;
            }
            Serverbound::ClientTickEnd => *self = Self::default(),
            Serverbound::Other => {}
        }
        Verdict::Forward
    }
}
