use crate::{Bounded, VarInt};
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
pub struct ServerboundHandshake<'a> {
    pub protocol_version: VarInt,
    pub server_address: Bounded<&'a str, 1024>,
    pub server_port: u16,
    pub intent: Intent,
}
