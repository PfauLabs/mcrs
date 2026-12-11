#![no_std]

#[cfg(test)]
extern crate alloc;

mod birth_clock;
mod game_pause;
mod pause_request;
mod tick;
mod tick_pace;

pub use birth_clock::BirthClock;
pub use game_pause::GamePause;
pub use game_pause::PauseWish;
pub use game_pause::game_tick_runs;
pub use game_pause::pause_ends;
pub use pause_request::PauseRequest;
pub use pause_request::PauseRule;
pub use tick::GameTickSystems;
pub use tick::TickSet;
pub use tick_pace::PaceEdit;
pub use tick_pace::SprintReport;
pub use tick_pace::TICK_SAMPLES;
pub use tick_pace::TickPace;
pub use tick_pace::tick_runs_normally;
