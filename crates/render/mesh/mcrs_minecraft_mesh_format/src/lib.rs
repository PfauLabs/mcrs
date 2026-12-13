#![cfg_attr(not(test), no_std)]
#![cfg_attr(
    test,
    expect(
        clippy::disallowed_methods,
        reason = "a test rewrites the generated shader header when asked through the environment"
    )
)]

mod draw_kind;
pub mod face_shade;
mod group;
pub mod pack;
pub mod pass;
mod quad_format;
pub mod tint;

pub use draw_kind::{Draw, DrawKind, SectionDraw};
pub use group::Group;
pub use quad_format::QuadFormat;
