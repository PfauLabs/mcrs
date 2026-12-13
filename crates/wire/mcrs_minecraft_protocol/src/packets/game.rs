use crate::packets::common::KeepAlive;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_wire::{Decode, Encode};

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundBundleDelimiter;

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundDisconnect {
    pub reason: Text,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundKeepAlive(pub KeepAlive);

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundStartConfiguration;

#[derive(Clone, Debug, Encode, Decode)]
pub struct ServerboundConfigurationAcknowledged;

#[derive(Clone, Debug, Encode, Decode)]
pub struct ServerboundKeepAlive(pub KeepAlive);
