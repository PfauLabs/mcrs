use crate::{ConnectionState, Packet, PacketSide};
use mcrs_minecraft_wire::{Bounded, VarInt};
use mcrs_minecraft_wire::{Decode, Encode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub enum Intent {
    Status = 1,
    Login = 2,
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
