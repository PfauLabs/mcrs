mod block_support;
mod code_rules;
mod connections;
mod face_test;
mod placing;

pub use block_support::{BlockSupport, Missing, SupportIssue};
pub use connections::{BlockConnections, SupportAndConnections};
pub use placing::{BlockPlacing, Spot, replaceable_beside};
