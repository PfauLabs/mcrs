use std::fmt;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use crate::{Context, Encode, Result, VarInt};
use mcrs_minecraft_wire::Sink;

pub trait Packet: std::fmt::Debug {
    const ID: i32;
    const NAME: &'static str;
    const SIDE: PacketSide;
    const STATE: ConnectionState;

    fn encode_with_id(&self, out: &mut impl Sink) -> Result<()>
    where
        Self: Encode,
    {
        VarInt(Self::ID)
            .encode(out)
            .context("failed to encode packet ID")?;

        self.encode(out)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum PacketSide {
    Clientbound,
    Serverbound,
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub enum ConnectionState {
    Handshaking,
    Status,
    Login,
    Configuration,
    Game,
}

pub struct EncodedBody<'a, P>(&'a [u8], PhantomData<fn() -> P>);

impl<'a, P: Packet> EncodedBody<'a, P> {
    pub fn new(body: &'a [u8]) -> Self {
        Self(body, PhantomData)
    }
}

impl<P: Packet> fmt::Debug for EncodedBody<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({} bytes)", P::NAME, self.0.len())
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
        out.put(self.0);
        Ok(())
    }
}
