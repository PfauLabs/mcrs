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

mod air;
mod box_region;
mod built_json;
mod corpus_path;
mod dump_placements;
mod files_with_extension;
mod reencode;
mod registry;
mod templates;

pub use air::AIR;
pub use box_region::{BoxRegion, with_site};
pub use corpus_path::{packs, vanilla_file, vanilla_files};
pub use dump_placements::{dump_placements, dump_string};
pub use files_with_extension::json_files;
pub use reencode::{reencode, same_json};
pub use registry::{read, registry, round_trips};
pub use templates::{is_built_template, template, templates};
