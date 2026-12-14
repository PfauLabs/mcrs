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
mod refs;
mod registries;
mod registry;
mod source;
mod tag_entry;
mod tags;

#[cfg(feature = "bevy")]
pub use bevy::CurrentRegistries;
pub use builder::{Coverage, Entry, EntryTable, RegistriesBuilder, RegistryInput, TagFill};
pub use declaration::{Content, DataDeclaration, Declaration, DeclarationSources};
pub use diagnostics::{Diagnostic, Diagnostics, Missing, Referrer};
pub use mcrs_minecraft_registries_derive::{FromWire, Resolve, dispatch, registry_value};
pub use mcrs_minecraft_resource_id::{MissingRef, Namer, Resolve, ResolveError, Resolver};
pub use mcrs_minecraft_static_registry as static_key;
pub use mcrs_minecraft_static_registry::{StaticEntry, static_registry};
pub use mcrs_minecraft_wire::{BlockStates, FromWire, WireId, WireNames, wire_as_named};
pub use network::NetworkSnapshot;
pub use origin::Origin;
pub use refs::{Checked, IdSet, Inline, KeySet, Named, Ref, Refs, Resolved, Wire, WireSet};
pub use registries::{Holding, Registries, Stage};
pub use registry::{DataValue, Entries, Names, Registry};
pub use source::Source;
pub use tag_entry::TagEntry;
pub use tags::Tags;

#[doc(hidden)]
pub use mcrs_minecraft_static_registry::{__serde, __wire};
