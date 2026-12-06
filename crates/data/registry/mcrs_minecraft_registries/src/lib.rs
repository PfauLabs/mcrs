#![cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]

extern crate self as mcrs_minecraft_registries;

#[cfg(feature = "bevy")]
mod bevy;
mod builder;
mod declaration;
mod diagnostics;
pub mod dispatch;
mod network;
mod origin;
mod receive;
mod refs;
mod registries;
mod registry;
mod source;
mod tag_entry;
mod tags;
mod wire;

#[cfg(feature = "bevy")]
pub use bevy::CurrentRegistries;
pub use builder::{Coverage, Entry, EntryTable, RegistriesBuilder, RegistryInput, TagFill};
pub use declaration::{Content, DataDeclaration, Declaration, DeclarationSources};
pub use diagnostics::{Diagnostic, Diagnostics, Missing, Referrer};
pub use mcrs_minecraft_registries_derive::{FromWire, Resolve, dispatch, registry_value};
pub use mcrs_minecraft_resource::{MissingRef, Namer, Resolve, ResolveError, Resolver};
pub use mcrs_minecraft_static_registry as static_key;
pub use mcrs_minecraft_static_registry::{
    StaticEntry, decode_registry_id, encode_registry_id, static_registry,
};
pub use mcrs_minecraft_wire::{BlockStates, FromWire, WireId, WireNames, wire_as_named};
pub use network::NetworkSnapshot;
pub use origin::Origin;
pub use receive::{Received, ReceivedTags, receive};
pub use refs::{Checked, Inline, KeySet, Named, Ref, Refs, Resolved};
pub use registries::{Registries, Stage};
pub use registry::{DataValue, Entries, Registry};
pub use source::Source;
pub use tag_entry::TagEntry;
pub use tags::{IdSet, Tags};
pub use wire::{Wire, WireSet, decode_holder_id, encode_holder_id};

#[doc(hidden)]
pub use mcrs_minecraft_static_registry::{__serde, __wire};
