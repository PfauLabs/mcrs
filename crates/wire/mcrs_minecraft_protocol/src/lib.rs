#![doc = include_str!("../README.md")]
#![deny(
    rustdoc::broken_intra_doc_links,
    rustdoc::private_intra_doc_links,
    rustdoc::missing_crate_level_docs,
    rustdoc::invalid_codeblock_attributes,
    rustdoc::invalid_rust_codeblocks,
    rustdoc::bare_urls,
    rustdoc::invalid_html_tags
)]
#![warn(
    trivial_casts,
    trivial_numeric_casts,
    unused_lifetimes,
    unused_import_braces,
    unreachable_pub,
    clippy::dbg_macro
)]

pub mod decode;
pub mod encode;
pub mod frame;
pub mod handshake;
mod login_version;
mod packet;
pub mod packets;
pub mod profile;
pub mod registry;
pub mod resource_pack;
pub mod setting;

pub use decode::PacketDecoder;
pub use encode::{PacketEncoder, RECORD_LENGTH_BYTES, WritePacket, write_record};
pub use frame::CompressionThreshold;
pub use login_version::{KeyForm, LoginVersion, PROTOCOL_26_3, SwitchMode};
pub use mcrs_minecraft_wire::{
    Bounded, Context, Decode, Encode, Error, ErrorKind, RawBytes, Result, VarInt, VarLong,
};
pub use packet::{ConnectionState, EncodedBody, Packet, PacketSide};
pub use {anyhow, bytes, mcrs_minecraft_nbt as nbt, mcrs_minecraft_wire as wire, uuid};
