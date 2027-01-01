use std::fmt;
use std::marker::PhantomData;

use mcrs_minecraft_wire::{Encode, Result, Sink, VarInt};

use mcrs_minecraft_nbt::Budget;

pub trait Packet: fmt::Debug {
    const ID: i32;
    const NAME: &'static str;
    const SIDE: PacketSide;
    const STATE: ConnectionState;

    fn charge_nbt(&self, _budget: &mut Budget) -> Result<()> {
        Ok(())
    }

    fn encode_with_id(&self, out: &mut impl Sink) -> Result<()>
    where
        Self: Encode,
    {
        VarInt(Self::ID).encode(out)?;
        self.encode(out)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum PacketSide {
    Clientbound,
    Serverbound,
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub enum ConnectionState {
    Handshaking,
    Status,
    Login,
    Configuration,
    Game,
}

pub struct EncodedBody<'a, P> {
    body: &'a [u8],
    packet: PhantomData<fn() -> P>,
}

impl<'a, P: Packet> EncodedBody<'a, P> {
    pub fn new(body: &'a [u8]) -> Self {
        Self {
            body,
            packet: PhantomData,
        }
    }
}

impl<P: Packet> Packet for EncodedBody<'_, P> {
    const ID: i32 = P::ID;
    const NAME: &'static str = P::NAME;
    const SIDE: PacketSide = P::SIDE;
    const STATE: ConnectionState = P::STATE;
}

impl<P> Encode for EncodedBody<'_, P> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        out.put(self.body);
        Ok(())
    }
}

impl<P: Packet> fmt::Debug for EncodedBody<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({} bytes)", P::NAME, self.body.len())
    }
}
