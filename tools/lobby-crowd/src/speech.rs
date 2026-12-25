use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_protocol::frame::TransformFault;
use mcrs_minecraft_protocol::frame::{FaultKind, FrameTransform, PacketFrame, Translated};
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol::{
    ConnectionState, Decode, Encode, PROTOCOL_1_21_4, PROTOCOL_1_21_11, PROTOCOL_26_1,
    PROTOCOL_26_2, VarInt,
};
use mcrs_minecraft_protocol_clientbound::packet_ids as clientbound;
use mcrs_minecraft_protocol_serverbound::packet_ids as serverbound;

pub(crate) const UNKNOWN_PACKET: i32 = i32::MAX;

#[derive(Clone, Copy)]
pub(crate) struct Speech {
    protocol: i32,
}

type Names = Option<&'static [&'static str]>;

fn names(tables: &'static [PacketNames], state: ConnectionState) -> Names {
    let table = tables.iter().find(|table| table.state == state)?;
    Some(table.names)
}

fn renumber(id: i32, from: Names, to: Names) -> Option<i32> {
    let name = from?.get(usize::try_from(id).ok()?)?;
    let row = to?.iter().position(|other| other == name)?;
    i32::try_from(row).ok()
}

impl Speech {
    pub fn of(protocol: i32) -> anyhow::Result<Self> {
        let known = [PROTOCOL_1_21_4, PROTOCOL_1_21_11, PROTOCOL_26_1];
        anyhow::ensure!(
            protocol == VERSION.protocol_version || known.contains(&protocol),
            "the bots speak the protocols {known:?} and {}, not {protocol}",
            VERSION.protocol_version
        );
        Ok(Self { protocol })
    }

    fn is_native(self) -> bool {
        self.protocol == VERSION.protocol_version
    }

    fn clientbound(self, state: ConnectionState) -> Names {
        let tables = match self.protocol {
            PROTOCOL_1_21_4 => clientbound::PACKET_NAMES_769,
            PROTOCOL_1_21_11 => clientbound::PACKET_NAMES_774,
            PROTOCOL_26_1 => clientbound::PACKET_NAMES_775,
            _ => clientbound::PACKET_NAMES_778,
        };
        names(tables, state)
    }

    fn serverbound(self) -> Names {
        let tables = match self.protocol {
            PROTOCOL_1_21_4 => serverbound::PACKET_NAMES_769,
            PROTOCOL_1_21_11 => serverbound::PACKET_NAMES_774,
            PROTOCOL_26_1 => serverbound::PACKET_NAMES_775,
            _ => serverbound::PACKET_NAMES_778,
        };
        names(tables, ConnectionState::Game)
    }

    pub(crate) fn native_id(self, state: ConnectionState, id: i32) -> i32 {
        if self.is_native() {
            return id;
        }
        let native = names(clientbound::PACKET_NAMES_778, state);
        renumber(id, self.clientbound(state), native).unwrap_or(UNKNOWN_PACKET)
    }

    fn write(self, id: i32, body: &[u8], out: &mut BytesMut) -> Option<()> {
        let native = names(serverbound::PACKET_NAMES_778, ConnectionState::Game);
        let name = *native?.get(usize::try_from(id).ok()?)?;
        let swings = name == "punch" && self.protocol <= PROTOCOL_26_2;
        let spoken = if swings { "swing" } else { name };
        let row = self
            .serverbound()?
            .iter()
            .position(|&other| other == spoken)?;
        VarInt(i32::try_from(row).ok()?).encode(out.writer()).ok()?;
        if swings {
            out.put_u8(0);
        } else if name == "accept_teleportation" && self.protocol <= PROTOCOL_26_2 {
            let teleport = VarInt::decode(&mut &body[..]).ok()?;
            teleport.encode(out.writer()).ok()?;
        } else {
            out.put_slice(body);
        }
        Some(())
    }
}

impl FrameTransform for Speech {
    type Buffers = ();
    type SharedForm = ();
    type Tally = ();

    fn capacity((): &()) -> usize {
        0
    }

    fn inbound(
        &mut self,
        frame: &PacketFrame,
        out: &mut Vec<PacketFrame>,
        (): &mut (),
    ) -> Result<Translated, TransformFault> {
        if self.is_native() {
            return Ok(Translated::Unchanged);
        }
        out.push(PacketFrame {
            id: self.native_id(ConnectionState::Game, frame.id),
            body: Bytes::clone(&frame.body),
        });
        Ok(Translated::Written)
    }

    fn outbound(
        &mut self,
        packet: &[u8],
        records: &mut BytesMut,
        (): &mut (),
    ) -> Result<Translated, TransformFault> {
        if self.is_native() {
            return Ok(Translated::Unchanged);
        }
        let fault = |id| TransformFault {
            id,
            kind: FaultKind::Internal,
        };
        let mut body = packet;
        let VarInt(id) = VarInt::decode(&mut body).map_err(|_| fault(-1))?;
        let start = records.len();
        records.put_u32(0);
        self.write(id, body, records).ok_or(fault(id))?;
        let length = u32::try_from(records.len() - start - 4).map_err(|_| fault(id))?;
        if let Some(prefix) = records.get_mut(start..start + 4) {
            prefix.copy_from_slice(&length.to_be_bytes());
        }
        Ok(Translated::Written)
    }

    fn frame(
        &mut self,
        _: &[u8],
        _: &mut BytesMut,
        (): &mut (),
    ) -> Result<Translated, TransformFault> {
        Ok(Translated::Unchanged)
    }

    fn connection_packet<'a>(
        &'a mut self,
        _: ConnectionState,
        native: &'a [u8],
        (): &'a mut (),
    ) -> &'a [u8] {
        native
    }
}
