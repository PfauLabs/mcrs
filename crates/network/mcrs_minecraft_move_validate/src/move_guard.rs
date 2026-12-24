use mcrs_minecraft_move_report::Serverbound;

use crate::Disconnect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Forward,
    Drop,
    Disconnect(Disconnect),
}

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, Default)]
pub struct MoveGuard {
    moved: bool,
    positioned: bool,
}

impl MoveGuard {
    pub fn serverbound(&mut self, packet: &Serverbound) -> Action {
        match packet {
            Serverbound::Move(player_move) => {
                let position = player_move.position.is_some();
                if position && self.positioned {
                    return Action::Disconnect(Disconnect::InvalidPlayerMovement);
                }
                if self.moved {
                    return Action::Drop;
                }
                self.moved = true;
                self.positioned = position;
            }
            Serverbound::ClientTickEnd => *self = Self::default(),
            Serverbound::Other => {}
        }
        Action::Forward
    }
}
