#![no_std]

extern crate alloc;

mod channel_types;
mod command_completed;
mod command_handoff;
mod dim_mail;
mod join_preparation;
mod player_roster;
mod shutdown_request;
mod to_coordinator;
mod to_muxer;

pub use channel_types::ToDim;
pub use command_completed::{CommandCompleted, LineEnded, LineId};
pub use command_handoff::{CommandHandoff, PlayerRun, SourceMob, SourceState};
pub use dim_mail::{
    DimMail, edit_bans, edit_clock, edit_ops, edit_server, edit_whitelist, request_shutdown,
};
pub use join_preparation::{JoinPose, JoinPrepared, PrepareJoin};
pub use player_roster::{ForeignPlayers, RosterRow};
pub use shutdown_request::ShutdownRequest;
pub use to_coordinator::RoutedInput;
pub use to_muxer::{ClientOutput, DimClosed, DimDelivered, DimOpened, RoutedDeparture};
