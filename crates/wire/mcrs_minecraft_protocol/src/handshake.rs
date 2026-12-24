use crate::{Bounded, ConnectionState, Packet, PacketSide, VarInt};
use mcrs_minecraft_wire::{Decode, Encode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub enum Intent {
    #[packet(tag = 1)]
    Status = 1,
    #[packet(tag = 2)]
    Login = 2,
    #[packet(tag = 3)]
    Transfer = 3,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct Handshake<'a, const HOST: usize> {
    pub protocol_version: VarInt,
    pub server_address: Bounded<&'a str, HOST>,
    pub server_port: u16,
    pub intent: Intent,
}

pub type ServerboundHandshake<'a> = Handshake<'a, 1024>;

pub type BungeeCordHandshake<'a> = Handshake<'a, 4096>;

impl Packet for BungeeCordHandshake<'_> {
    const ID: i32 = ServerboundHandshake::ID;
    const NAME: &'static str = ServerboundHandshake::NAME;
    const SIDE: PacketSide = ServerboundHandshake::SIDE;
    const STATE: ConnectionState = ServerboundHandshake::STATE;
}
