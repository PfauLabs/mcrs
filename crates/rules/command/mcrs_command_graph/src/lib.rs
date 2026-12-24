#![no_std]

extern crate alloc;

mod argument_handle;
mod build_error;
mod contains;
mod graph;
mod graph_builder;
mod node;
mod node_id;
mod node_kind;
mod requirement;
mod suggests;
mod usage;

pub use argument_handle::ArgumentHandle;
pub use build_error::BuildError;
pub use contains::Contains;
pub use graph::Graph;
pub use graph_builder::{ForkMode, GraphBuilder};
pub use node::Node;
pub use node_id::NodeId;
pub use node_kind::NodeKind;
pub use requirement::Requirement;
pub use suggests::Suggests;
pub use usage::{Presence, UsageDepth};
