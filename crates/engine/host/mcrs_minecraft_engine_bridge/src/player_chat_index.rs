use bevy_ecs::component::Component;
use bytes::{Buf, BufMut, Bytes, BytesMut};
use mcrs_minecraft_engine_bus::UnsignedPlayerChat;
use mcrs_minecraft_protocol::{Encode, Packet, Result, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerChat;
use std::io::Write;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlayerChatIndex(i32);

impl PlayerChatIndex {
    #[must_use]
    pub fn current(self) -> i32 {
        self.0
    }

    pub fn take(&mut self) -> VarInt {
        let index = self.0;
        self.0 = index.wrapping_add(1);
        VarInt(index)
    }

    pub fn start_play(&mut self) {
        self.0 = 0;
    }
}

pub(crate) fn encode_tail(chat: &UnsignedPlayerChat, out: &mut BytesMut) -> Result<Bytes> {
    out.clear();
    let placeholder = VarInt(0);
    if let Err(error) = chat.packet(placeholder).encode(out.writer()) {
        out.clear();
        return Err(error);
    }
    let mut tail = out.split().freeze();
    tail.advance(placeholder.written_size().min(tail.len()));
    Ok(tail)
}

#[derive(Debug)]
pub(crate) struct IndexedPlayerChat<'a> {
    pub(crate) index: VarInt,
    pub(crate) tail: &'a [u8],
}

impl Encode for IndexedPlayerChat<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.index.encode(&mut w)?;
        w.write_all(self.tail)?;
        Ok(())
    }
}

impl Packet for IndexedPlayerChat<'_> {
    const ID: i32 = ClientboundPlayerChat::ID;
    const NAME: &'static str = ClientboundPlayerChat::NAME;
    const SIDE: mcrs_minecraft_protocol::PacketSide = ClientboundPlayerChat::SIDE;
    const STATE: mcrs_minecraft_protocol::ConnectionState = ClientboundPlayerChat::STATE;
}
