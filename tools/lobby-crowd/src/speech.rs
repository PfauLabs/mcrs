use bytes::{BufMut, BytesMut};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_protocol::table::PacketNames;
use mcrs_minecraft_protocol::{
    ConnectionState, Decode, Encode, PROTOCOL_1_21_4, PROTOCOL_1_21_11, PROTOCOL_26_1,
    PROTOCOL_26_2, Packet, VarInt,
};
use mcrs_minecraft_protocol_clientbound::packet_ids as clientbound;
use mcrs_minecraft_protocol_serverbound::packet_ids as serverbound;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundPunch,
};

pub(crate) const UNKNOWN_PACKET: i32 = i32::MAX;

pub(crate) struct Speech {
    protocol: i32,
    heard: Vec<i32>,
    spoken: Vec<Option<i32>>,
}

type Names = Option<&'static [&'static str]>;

fn names(tables: &'static [PacketNames], state: ConnectionState) -> Names {
    let table = tables.iter().find(|table| table.state == state)?;
    Some(table.names)
}

fn row(table: Names, name: &str) -> Option<i32> {
    let row = table?.iter().position(|&other| other == name)?;
    i32::try_from(row).ok()
}

fn renumber(id: i32, from: Names, to: Names) -> Option<i32> {
    let name = from?.get(usize::try_from(id).ok()?)?;
    row(to, name)
}

impl Speech {
    pub fn of(protocol: i32) -> anyhow::Result<Self> {
        let known = [PROTOCOL_1_21_4, PROTOCOL_1_21_11, PROTOCOL_26_1];
        anyhow::ensure!(
            protocol == VERSION.protocol_version || known.contains(&protocol),
            "the bots speak the protocols {known:?} and {}, not {protocol}",
            VERSION.protocol_version
        );
        let mut speech = Self {
            protocol,
            heard: Vec::new(),
            spoken: Vec::new(),
        };
        if !speech.is_native() {
            speech.learn();
        }
        Ok(speech)
    }

    fn learn(&mut self) {
        let state = ConnectionState::Game;
        let theirs = self.clientbound(state);
        let native = names(clientbound::PACKET_NAMES_778, state);
        self.heard = (0..theirs.map_or(0, <[_]>::len))
            .map(|id| {
                let id = i32::try_from(id).ok();
                id.and_then(|id| renumber(id, theirs, native))
                    .unwrap_or(UNKNOWN_PACKET)
            })
            .collect();
        let theirs = self.serverbound();
        let native = names(serverbound::PACKET_NAMES_778, state);
        self.spoken = native
            .into_iter()
            .flatten()
            .map(|&name| {
                let swings = name == ServerboundPunch::NAME && self.protocol <= PROTOCOL_26_2;
                row(theirs, if swings { "swing" } else { name })
            })
            .collect();
    }

    pub(crate) fn is_native(&self) -> bool {
        self.protocol == VERSION.protocol_version
    }

    fn clientbound(&self, state: ConnectionState) -> Names {
        let tables = match self.protocol {
            PROTOCOL_1_21_4 => clientbound::PACKET_NAMES_769,
            PROTOCOL_1_21_11 => clientbound::PACKET_NAMES_774,
            PROTOCOL_26_1 => clientbound::PACKET_NAMES_775,
            _ => clientbound::PACKET_NAMES_778,
        };
        names(tables, state)
    }

    fn serverbound(&self) -> Names {
        let tables = match self.protocol {
            PROTOCOL_1_21_4 => serverbound::PACKET_NAMES_769,
            PROTOCOL_1_21_11 => serverbound::PACKET_NAMES_774,
            PROTOCOL_26_1 => serverbound::PACKET_NAMES_775,
            _ => serverbound::PACKET_NAMES_778,
        };
        names(tables, ConnectionState::Game)
    }

    pub(crate) fn configuration_id(&self, id: i32) -> i32 {
        if self.is_native() {
            return id;
        }
        let state = ConnectionState::Configuration;
        let native = names(clientbound::PACKET_NAMES_778, state);
        renumber(id, self.clientbound(state), native).unwrap_or(UNKNOWN_PACKET)
    }

    pub(crate) fn game_id(&self, id: i32) -> i32 {
        if self.is_native() {
            return id;
        }
        let heard = usize::try_from(id).ok().and_then(|id| self.heard.get(id));
        heard.copied().unwrap_or(UNKNOWN_PACKET)
    }

    pub(crate) fn translate(&self, packet: &[u8], out: &mut BytesMut) -> Option<()> {
        let mut body = packet;
        let VarInt(id) = VarInt::decode(&mut body).ok()?;
        let row = (*self.spoken.get(usize::try_from(id).ok()?)?)?;
        VarInt(row).encode(out.writer()).ok()?;
        if id == ServerboundPunch::ID && self.protocol <= PROTOCOL_26_2 {
            out.put_u8(0);
        } else if id == ServerboundAcceptTeleportation::ID && self.protocol <= PROTOCOL_26_2 {
            let teleport = VarInt::decode(&mut body).ok()?;
            teleport.encode(out.writer()).ok()?;
        } else {
            out.put_slice(body);
        }
        Some(())
    }
}
