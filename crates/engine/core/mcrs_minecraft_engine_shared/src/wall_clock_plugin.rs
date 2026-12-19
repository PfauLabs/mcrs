use std::time::{Instant, SystemTime, UNIX_EPOCH};

use bevy_app::{App, Plugin};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_bus::WallClock;

pub struct WallClockPlugin;

impl Plugin for WallClockPlugin {
    fn build(&self, app: &mut App) {
        let unix_millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        app.insert_resource(WallClockStart::new(unix_millis));
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct WallClockStart {
    unix_millis: u64,
    at: Instant,
}

impl WallClockStart {
    #[must_use]
    pub fn new(unix_millis: u64) -> Self {
        Self {
            unix_millis,
            at: Instant::now(),
        }
    }

    #[must_use]
    pub fn now(self) -> WallClock {
        let elapsed = u64::try_from(self.at.elapsed().as_millis()).unwrap_or(u64::MAX);
        WallClock {
            unix_millis: self.unix_millis.saturating_add(elapsed),
        }
    }
}
