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

pub mod client_information;
pub mod common;
pub mod configuration;
pub mod decode;
pub mod encode;
mod endpoint_profile;
pub mod frame;
pub mod game;
pub mod handshake;
pub mod login;
pub mod login_26_3;
mod packed_packet;
mod packet;
mod packet_error;
pub mod status;
pub mod table;

pub use decode::PacketDecoder;
pub use encode::{
    PacketEncoder, RECORD_LENGTH_BYTES, TruncatedRecord, WritePacket, record_packets,
    translate_records, write_headed_record, write_raw_record, write_record,
};
pub use endpoint_profile::{
    EndpointProfile, KeyForm, PROTOCOL_1_21_4, PROTOCOL_1_21_5, PROTOCOL_1_21_6, PROTOCOL_1_21_7,
    PROTOCOL_1_21_9, PROTOCOL_1_21_11, PROTOCOL_26_1, PROTOCOL_26_2, PROTOCOL_26_3, SwitchMode,
};
pub use frame::CompressionThreshold;
pub use mcrs_minecraft_wire::{
    Bounded, Context, Decode, Encode, Error, ErrorKind, RawBytes, Result, VarInt, VarLong,
};
pub use packed_packet::{PackedForm, PackedPacket, PacketUnpacker};
pub use packet::{ConnectionState, EncodedBody, Packet, PacketSide};
pub use packet_error::PacketError;
pub use {bytes, mcrs_minecraft_nbt as nbt, mcrs_minecraft_wire as wire, uuid};
