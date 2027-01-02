#![cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]

mod diagnostic;
mod directory_entry;
mod entry_path;
mod filter;
mod json;
mod lenient;
mod metadata;
mod pack;
mod pack_conflict;
mod pack_storage;
mod pattern_error;
mod root;
mod stack;
mod typed;
mod zip_pack;

pub use diagnostic::{Level, PackDiagnostic};
pub use directory_entry::DirectoryEntry;
pub use entry_path::entry_path;
pub use filter::Pattern;
pub use json::{JsonError, read_json};
pub use pack::{
    AvailablePack, Features, HiddenFile, KnownPack, PackContent, PackFile, PackFiles, PackIndex,
    PackListing, PackSelection, PackStack, PackType, StackedPack, VANILLA_PACK,
};
pub use pack_conflict::PackConflict;
pub use pack_storage::PackStorage;
pub use pattern_error::PatternError;
pub use root::{
    DirectoryPacks, PACKS_ROOT, PackSource, ReadError, RootPacks, VANILLA_ROOT, below_vanilla_root,
    read_json_files, read_vanilla,
};
pub use stack::{SelectedStack, StackMode, pack_stack};
pub use typed::Typed;
pub use zip_pack::ZipPack;
