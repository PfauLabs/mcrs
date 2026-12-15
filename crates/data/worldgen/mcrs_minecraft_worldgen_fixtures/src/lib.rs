#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "test support reports a failure by panicking"
)]
#![expect(
    clippy::disallowed_types,
    reason = "test support re-encodes a value into JSON for comparison"
)]

mod built_json;
mod corpus_path;
mod dump_placements;
mod fake_volume;
mod files_with_extension;
mod reencode;
mod registry;
mod templates;

pub use built_json::{built_biomes, built_template_pools};
pub use corpus_path::{assets_dir, corpus_path, packs, vanilla_dir, worldgen_dir};
pub use dump_placements::{dump_placements, dump_string};
pub use fake_volume::{AIR, FakeVolume, with_site};
pub use files_with_extension::{json_files, nbt_files};
pub use reencode::{reencode, same_json};
pub use registry::{read, registry, round_trips};
pub use templates::{is_built_template, template, templates};
