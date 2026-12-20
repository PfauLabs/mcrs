mod block_support;
mod connections;
mod face_test;
mod placing;

pub use block_support::{BlockSupport, Missing, SupportIssue};
pub use connections::{BlockConnections, SupportAndConnections};
pub use placing::{BlockPlacing, Spot};
