use bytes::BytesMut;
use glam::DVec3;
use mcrs_minecraft_protocol::{PacketError, write_record};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundEntityPositionSync, ClientboundRotateHead, PositionPath, VecDelta,
};
use mcrs_minecraft_protocol_field::ByteAngle;
use mcrs_minecraft_protocol_field::position_delta;
use mcrs_minecraft_wire::VarInt;

use crate::move_choice::{Contact, Due, MoveChoice, Resync};
use mcrs_minecraft_replication::Pose;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DeltaBase {
    pub(crate) position: DVec3,
    pub(crate) yaw: ByteAngle,
    pub(crate) pitch: ByteAngle,
}

impl DeltaBase {
    pub(crate) fn new(pose: &Pose) -> Self {
        Self {
            position: pose.position,
            yaw: ByteAngle::from_degrees(pose.look.yaw),
            pitch: ByteAngle::from_degrees(pose.look.pitch),
        }
    }

    pub(crate) fn advance(
        &mut self,
        id: VarInt,
        pose: &Pose,
        resync: Resync,
        bytes: &mut BytesMut,
    ) -> Result<(), PacketError> {
        let next = Self::new(pose);
        let delta = position_delta::encode(self.position, next.position);
        let due = Due {
            position: delta != Some([0; 3]),
            rotation: (next.yaw, next.pitch) != (self.yaw, self.pitch),
        };
        match MoveChoice::choose(resync, due, || delta.map(VecDelta::Linear)) {
            MoveChoice::Sync => write_sync(id, pose, bytes)?,
            MoveChoice::Still => {}
            MoveChoice::Relative(relative) => all_or_nothing(bytes, |bytes| {
                relative.write(id, next.yaw, next.pitch, Contact::OnGround, bytes)?;
                self.write_head(id, next.yaw, bytes)
            })?,
        }
        *self = next;
        Ok(())
    }

    fn write_head(
        &self,
        id: VarInt,
        head_yaw: ByteAngle,
        bytes: &mut BytesMut,
    ) -> Result<(), PacketError> {
        if head_yaw == self.yaw {
            return Ok(());
        }
        write_record(
            bytes,
            &ClientboundRotateHead {
                entity_id: id,
                y_head_rot: head_yaw,
            },
        )
    }
}

fn write_sync(id: VarInt, pose: &Pose, bytes: &mut BytesMut) -> Result<(), PacketError> {
    write_record(
        bytes,
        &ClientboundEntityPositionSync {
            entity_id: id,
            position: PositionPath::Linear(pose.position),
            look: pose.look,
            head_yaw: pose.look.yaw,
            on_ground: true,
        },
    )
}

pub(crate) fn all_or_nothing(
    bytes: &mut BytesMut,
    write: impl FnOnce(&mut BytesMut) -> Result<(), PacketError>,
) -> Result<(), PacketError> {
    let start = bytes.len();
    let written = write(bytes);
    if written.is_err() {
        bytes.truncate(start);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundMoveEntityPos, ClientboundMoveEntityRot,
    };
    use mcrs_minecraft_replication::record;

    fn at(x: f64, yaw: f32) -> Pose {
        Pose {
            position: DVec3::new(x, 64.0, 0.0),
            look: Look { yaw, pitch: 0.0 },
        }
    }

    fn sync(id: VarInt, x: f64) -> Result<Bytes, PacketError> {
        record(&ClientboundEntityPositionSync {
            entity_id: id,
            position: PositionPath::Linear(DVec3::new(x, 64.0, 0.0)),
            look: Look::default(),
            head_yaw: 0.0,
            on_ground: true,
        })
    }

    fn advance(base: &mut DeltaBase, pose: &Pose, resync: Resync) -> Result<Bytes, PacketError> {
        let mut bytes = BytesMut::new();
        base.advance(VarInt(3), pose, resync, &mut bytes)?;
        Ok(bytes.freeze())
    }

    #[test]
    fn small_steps_are_relative_and_a_long_jump_is_absolute() -> Result<(), PacketError> {
        let mut base = DeltaBase::new(&at(0.0, 0.0));

        let walked = advance(&mut base, &at(0.5, 0.0), Resync::NotDue)?;
        let expected = record(&ClientboundMoveEntityPos {
            entity_id: VarInt(3),
            delta: VecDelta::Linear([2048, 0, 0]),
            on_ground: true,
        })?;
        assert_eq!(
            walked, expected,
            "a small step without a turn is one relative move"
        );

        let jumped = advance(&mut base, &at(20.0, 0.0), Resync::NotDue)?;
        assert_eq!(jumped, sync(VarInt(3), 20.0)?);
        assert!(advance(&mut base, &at(20.0, 0.0), Resync::NotDue)?.is_empty());
        Ok(())
    }

    #[test]
    fn a_due_sync_is_absolute_even_for_a_small_step() -> Result<(), PacketError> {
        let mut base = DeltaBase::new(&at(0.0, 0.0));

        let moved = advance(&mut base, &at(0.5, 0.0), Resync::Due)?;

        assert_eq!(moved, sync(VarInt(3), 0.5)?);
        Ok(())
    }

    #[test]
    fn a_turn_sends_the_look_in_degrees_and_the_head() -> Result<(), PacketError> {
        let mut base = DeltaBase::new(&at(0.0, 0.0));
        let angle = ByteAngle::from_degrees(90.0);

        let turned = advance(&mut base, &at(0.0, 90.0), Resync::NotDue)?;

        let rotate = record(&ClientboundMoveEntityRot {
            entity_id: VarInt(3),
            y_rot: angle,
            x_rot: ByteAngle(0),
            on_ground: true,
        })?;
        let head = record(&ClientboundRotateHead {
            entity_id: VarInt(3),
            y_head_rot: angle,
        })?;
        assert_eq!(turned, [rotate, head].concat());
        Ok(())
    }
}
