use mcrs_minecraft_core::Look;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundMovePlayerPosRot,
};
use mcrs_minecraft_protocol_serverbound::{MoveFlags, Position};

#[derive(Default)]
pub(crate) struct Pose {
    position: Position,
    look: Look,
    accepted: bool,
}

impl Pose {
    pub(crate) fn look(&self) -> Look {
        self.look
    }

    pub(crate) fn accepted_position(&self) -> Option<Position> {
        self.accepted.then_some(self.position)
    }

    pub(crate) fn clear_accepted(&mut self) {
        self.accepted = false;
    }

    pub(crate) fn accept(
        &mut self,
        packet: &ClientboundPlayerPosition,
    ) -> ServerboundAcceptTeleportation {
        self.position = packet
            .flags
            .resolve_position(self.position.into(), packet.position)
            .into();
        self.look = packet
            .flags
            .resolve_look(self.look, packet.look)
            .limit_pitch();
        self.accepted = true;
        ServerboundAcceptTeleportation {
            teleport_id: packet.teleport_id,
            position: self.position,
            look: self.look,
        }
    }

    pub(crate) fn move_pos_rot(&self) -> Option<ServerboundMovePlayerPosRot> {
        self.accepted.then_some(ServerboundMovePlayerPosRot {
            position: self.position,
            look: self.look,
            flags: MoveFlags::new().with_on_ground(true),
        })
    }
}
