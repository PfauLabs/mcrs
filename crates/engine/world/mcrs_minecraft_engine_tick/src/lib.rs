#![no_std]

#[cfg(test)]
extern crate alloc;

mod birth_clock;
mod command_settle;
mod game_pause;
mod loop_stats;
mod messages_pending;
mod pause_request;
mod tick;
mod tick_pace;
mod tick_state;
mod tick_timing;

pub use birth_clock::BirthClock;
pub use command_settle::CommandSettle;
pub use command_settle::SettleSet;
pub use game_pause::GamePause;
pub use game_pause::PauseWish;
pub use game_pause::game_tick_runs;
pub use game_pause::pause_ends;
pub use loop_stats::{LoopStats, NO_TICK_TIMES, TickTimes};
pub use messages_pending::messages_pending;
pub use pause_request::PauseRequest;
pub use pause_request::PauseRule;
pub use tick::GameTickSystems;
pub use tick::TickSet;
pub use tick_pace::SprintReport;
pub use tick_pace::TICK_SAMPLES;
pub use tick_pace::TickPace;
pub use tick_state::PaceEdit;
pub use tick_state::TickState;
pub use tick_state::tick_runs_normally;
pub use tick_timing::TickTiming;
