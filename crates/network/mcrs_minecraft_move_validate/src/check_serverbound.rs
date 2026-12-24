use glam::DVec3;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_protocol::table::game_serverbound::NAMES;
use mcrs_minecraft_protocol::table::row_of;
use mcrs_minecraft_wire::{Decode, VarInt};

use mcrs_minecraft_move_report::{Move, Serverbound};

use crate::{Disconnect, Verdict};

const fn id(name: &str) -> i32 {
    let row = row_of(NAMES, name);
    assert!(row.is_some(), "the name is not a row of the play table");
    match row {
        Some(id) => id,
        None => -1,
    }
}

const ACCEPT_TELEPORTATION: i32 = id("accept_teleportation");
const CLIENT_TICK_END: i32 = id("client_tick_end");
const MOVE_PLAYER_POS: i32 = id("move_player_pos");
const MOVE_PLAYER_POS_ROT: i32 = id("move_player_pos_rot");
const MOVE_PLAYER_ROT: i32 = id("move_player_rot");
const MOVE_PLAYER_STATUS_ONLY: i32 = id("move_player_status_only");
const MOVE_VEHICLE: i32 = id("move_vehicle");
const PLAYER_ABILITIES: i32 = id("player_abilities");
const PLAYER_COMMAND: i32 = id("player_command");
const PLAYER_INPUT: i32 = id("player_input");
const PLAYER_LOADED: i32 = id("player_loaded");
const PONG: i32 = id("pong");

const LAST_PLAYER_ACTION: i32 = 6;

#[must_use]
pub fn check_serverbound(id: i32, body: &[u8]) -> Verdict {
    match decode(id, Fields(body)) {
        Ok(packet) => Verdict::Pass(packet),
        Err(refused) => Verdict::Disconnect(refused),
    }
}

fn check_pose(position: Option<DVec3>, look: Option<Look>) -> Result<(), Disconnect> {
    if position.is_some_and(|position| !position.is_finite())
        || look.is_some_and(|look| !look.is_finite())
    {
        return Err(Disconnect::InvalidPlayerMovement);
    }
    Ok(())
}

fn decode(id: i32, mut fields: Fields<'_>) -> Result<Serverbound, Disconnect> {
    let packet = match id {
        MOVE_PLAYER_POS => {
            let position = fields.position()?;
            fields.player_move(Some(position), None)?
        }
        MOVE_PLAYER_POS_ROT => {
            let position = fields.position()?;
            let look = fields.look()?;
            fields.player_move(Some(position), Some(look))?
        }
        MOVE_PLAYER_ROT => {
            let look = fields.look()?;
            fields.player_move(None, Some(look))?
        }
        MOVE_PLAYER_STATUS_ONLY => fields.player_move(None, None)?,
        ACCEPT_TELEPORTATION => {
            fields.var_int()?;
            let position = fields.position()?;
            let look = fields.look()?;
            fields.end()?;
            check_pose(Some(position), Some(look))?;
            Serverbound::Other
        }
        MOVE_VEHICLE => {
            let position = fields.position()?;
            let look = fields.look()?;
            fields.byte()?;
            fields.end()?;
            if !position.is_finite() || !look.is_finite() {
                return Err(Disconnect::InvalidVehicleMovement);
            }
            Serverbound::Other
        }
        PLAYER_INPUT | PLAYER_ABILITIES => {
            fields.byte()?;
            Serverbound::Other
        }
        PLAYER_COMMAND => {
            fields.var_int()?;
            let action = fields.var_int()?;
            fields.var_int()?;
            if !(0..=LAST_PLAYER_ACTION).contains(&action) {
                return Err(Disconnect::Malformed);
            }
            Serverbound::Other
        }
        CLIENT_TICK_END => Serverbound::ClientTickEnd,
        PLAYER_LOADED => Serverbound::Other,
        PONG => {
            fields.i32()?;
            Serverbound::Other
        }
        _ => {
            fields.0 = &[];
            Serverbound::Other
        }
    };
    fields.end()?;
    if let Serverbound::Move(Move { position, look, .. }) = packet {
        check_pose(position, look)?;
    }
    Ok(packet)
}

struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn end(&self) -> Result<(), Disconnect> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Disconnect::Malformed)
        }
    }

    fn field<T>(&mut self) -> Result<T, Disconnect>
    where
        T: for<'b> Decode<'b>,
    {
        T::decode(&mut self.0).map_err(|_| Disconnect::Malformed)
    }

    fn byte(&mut self) -> Result<u8, Disconnect> {
        self.field()
    }

    fn i32(&mut self) -> Result<i32, Disconnect> {
        self.field()
    }

    fn var_int(&mut self) -> Result<i32, Disconnect> {
        self.field().map(|VarInt(value)| value)
    }

    fn position(&mut self) -> Result<DVec3, Disconnect> {
        self.field()
    }

    fn look(&mut self) -> Result<Look, Disconnect> {
        self.field()
    }

    fn player_move(
        &mut self,
        position: Option<DVec3>,
        look: Option<Look>,
    ) -> Result<Serverbound, Disconnect> {
        let flags = self.byte()?;
        Ok(Serverbound::Move(Move {
            position,
            look,
            on_ground: flags & 0x01 != 0,
            horizontal_collision: flags & 0x02 != 0,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(x: f64, y: f64, z: f64) -> Vec<u8> {
        [x, y, z]
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    fn look(yaw: f32, pitch: f32) -> Vec<u8> {
        [yaw, pitch]
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    fn disconnect_of(id: i32, body: &[u8]) -> Option<Disconnect> {
        match check_serverbound(id, body) {
            Verdict::Pass(_) => None,
            Verdict::Disconnect(disconnect) => Some(disconnect),
        }
    }

    #[test]
    fn each_row_of_the_value_table_gets_its_response() {
        let values = [
            (f64::NAN, false),
            (f64::INFINITY, false),
            (f64::NEG_INFINITY, false),
            (-0.0, true),
            (1.0e38, true),
        ];
        for (value, finite) in values {
            let player = (!finite).then_some(Disconnect::InvalidPlayerMovement);
            let vehicle = (!finite).then_some(Disconnect::InvalidVehicleMovement);
            for axis in 0..5 {
                let mut fields = [0.0; 5];
                fields[axis] = value;
                let position = pos(fields[0], fields[1], fields[2]);
                let rotation = look(fields[3] as f32, fields[4] as f32);
                let packets = [
                    (
                        MOVE_PLAYER_POS_ROT,
                        [&position[..], &rotation, &[0]].concat(),
                    ),
                    (
                        ACCEPT_TELEPORTATION,
                        [&[1], &position[..], &rotation].concat(),
                    ),
                ];
                for (id, body) in packets {
                    assert_eq!(disconnect_of(id, &body), player, "{id}, {fields:?}");
                }
                let vehicle_move = [&position[..], &rotation, &[0]].concat();
                assert_eq!(disconnect_of(MOVE_VEHICLE, &vehicle_move), vehicle);
                let only = if axis < 3 {
                    (MOVE_PLAYER_POS, [&position[..], &[0]].concat())
                } else {
                    (MOVE_PLAYER_ROT, [&rotation[..], &[0]].concat())
                };
                assert_eq!(disconnect_of(only.0, &only.1), player, "{fields:?}");
            }
        }
        assert_eq!(disconnect_of(PLAYER_COMMAND, &[1, 6, 0]), None);
        assert_eq!(
            disconnect_of(PLAYER_COMMAND, &[1, 7, 0]),
            Some(Disconnect::Malformed)
        );
    }

    #[test]
    fn a_packet_of_another_size_disconnects() {
        let fixed = [
            (MOVE_PLAYER_POS, 25),
            (MOVE_PLAYER_POS_ROT, 33),
            (MOVE_PLAYER_ROT, 9),
            (MOVE_PLAYER_STATUS_ONLY, 1),
            (PLAYER_INPUT, 1),
            (PLAYER_ABILITIES, 1),
            (CLIENT_TICK_END, 0),
            (PLAYER_LOADED, 0),
            (PONG, 4),
            (MOVE_VEHICLE, 33),
        ];
        for (id, size) in fixed {
            for len in 0..=40 {
                let malformed = disconnect_of(id, &vec![0; len]) == Some(Disconnect::Malformed);
                assert_eq!(malformed, len != size, "packet {id}, {len} bytes");
            }
        }

        let rest = [pos(0.5, 64.0, -0.5), look(0.0, 0.0)].concat();
        let ids: [&[u8]; 3] = [&[0x01], &[0x80, 0x01], &[0xff, 0xff, 0xff, 0xff, 0x07]];
        for id in ids {
            let accept = [id, &rest].concat();
            assert_eq!(
                disconnect_of(ACCEPT_TELEPORTATION, &accept),
                None,
                "{}",
                accept.len()
            );
            let longer = [&accept[..], &[0]].concat();
            assert_eq!(
                disconnect_of(ACCEPT_TELEPORTATION, &longer),
                Some(Disconnect::Malformed)
            );
        }

        let longest = [
            0xff, 0xff, 0xff, 0xff, 0x0f, 6, 0xff, 0xff, 0xff, 0xff, 0x0f,
        ];
        assert_eq!(disconnect_of(PLAYER_COMMAND, &longest), None);
        let too_long_var_int = [0xff, 0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0];
        assert_eq!(
            disconnect_of(PLAYER_COMMAND, &too_long_var_int),
            Some(Disconnect::Malformed)
        );
        assert_eq!(
            disconnect_of(PLAYER_COMMAND, &[0, 0]),
            Some(Disconnect::Malformed)
        );
        assert_eq!(
            disconnect_of(PLAYER_COMMAND, &[0, 0, 0, 0]),
            Some(Disconnect::Malformed)
        );
    }
}
