use bevy_ecs::prelude::Resource;
use mcrs_minecraft_engine_shared::Weather;

pub const CLEAR_MIN_TICKS: u32 = 12_000;
pub const CLEAR_MAX_TICKS: u32 = 180_000;
pub const RAIN_MIN_TICKS: u32 = 12_000;
pub const RAIN_MAX_TICKS: u32 = 24_000;
pub const THUNDER_MIN_TICKS: u32 = 3_600;
pub const THUNDER_MAX_TICKS: u32 = 15_600;
pub const THUNDER_CLEAR_MIN_TICKS: u32 = 12_000;
pub const THUNDER_CLEAR_MAX_TICKS: u32 = 180_000;
pub const LEVEL_STEP_PER_TICK: f32 = 0.01;
pub const DEFAULT_LIGHTNING_INTERVAL_TICKS: u32 = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeatherPhase {
    #[default]
    Clear,
    Rain,
    Thunder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeatherStep {
    pub rain_started: bool,
    pub rain_ended: bool,
    pub rain_level_changed: Option<f32>,
    pub thunder_level_changed: Option<f32>,
    pub strike_lightning: bool,
}

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct WeatherCycle {
    pub phase: WeatherPhase,
    pub clear_ticks: u32,
    pub rain_ticks: u32,
    pub thunder_ticks: u32,
    pub raining: bool,
    pub thundering: bool,
    pub rain_level: f32,
    pub thunder_level: f32,
    pub lightning_interval_ticks: u32,
    pub lightning_cooldown_ticks: u32,
}

impl Default for WeatherCycle {
    fn default() -> Self {
        Self {
            phase: WeatherPhase::Clear,
            clear_ticks: 0,
            rain_ticks: CLEAR_MIN_TICKS,
            thunder_ticks: THUNDER_CLEAR_MIN_TICKS,
            raining: false,
            thundering: false,
            rain_level: 0.0,
            thunder_level: 0.0,
            lightning_interval_ticks: DEFAULT_LIGHTNING_INTERVAL_TICKS,
            lightning_cooldown_ticks: DEFAULT_LIGHTNING_INTERVAL_TICKS,
        }
    }
}

impl WeatherCycle {
    pub fn set_clear(&mut self, duration_ticks: u32) {
        self.clear_ticks = duration_ticks;
        self.rain_ticks = 0;
        self.thunder_ticks = 0;
        self.raining = false;
        self.thundering = false;
        self.phase = WeatherPhase::Clear;
    }

    pub fn set_rain(&mut self, duration_ticks: u32) {
        self.clear_ticks = 0;
        self.rain_ticks = duration_ticks;
        self.thunder_ticks = 0;
        self.raining = true;
        self.thundering = false;
        self.phase = WeatherPhase::Rain;
    }

    pub fn set_thunder(&mut self, duration_ticks: u32) {
        self.clear_ticks = 0;
        self.rain_ticks = duration_ticks;
        self.thunder_ticks = duration_ticks;
        self.raining = true;
        self.thundering = true;
        self.phase = WeatherPhase::Thunder;
    }

    pub fn apply_host_weather(&mut self, weather: Weather) {
        if weather.raining && weather.thundering {
            self.set_thunder(weather.thunder_ticks.max(1));
        } else if weather.raining {
            self.set_rain(weather.rain_ticks.max(1));
        } else if weather.clear_ticks > 0 {
            self.set_clear(weather.clear_ticks);
        } else if self.raining || self.thundering {
            self.set_clear(0);
        } else if self.clear_ticks > 0 {
            self.clear_ticks = 0;
        }
    }

    pub fn step(
        &mut self,
        advance_weather: bool,
        draw_range: &mut impl FnMut(u32, u32) -> u32,
    ) -> WeatherStep {
        let prev_raining = self.raining;
        let prev_rain_level = self.rain_level;
        let prev_thunder_level = self.thunder_level;

        if advance_weather {
            self.advance_timers(draw_range);
        }

        self.phase = if self.raining && self.thundering {
            WeatherPhase::Thunder
        } else if self.raining {
            WeatherPhase::Rain
        } else {
            WeatherPhase::Clear
        };

        let rain_delta = if self.raining {
            LEVEL_STEP_PER_TICK
        } else {
            -LEVEL_STEP_PER_TICK
        };
        let thunder_delta = if self.thundering {
            LEVEL_STEP_PER_TICK
        } else {
            -LEVEL_STEP_PER_TICK
        };
        self.rain_level = (self.rain_level + rain_delta).clamp(0.0, 1.0);
        self.thunder_level = (self.thunder_level + thunder_delta).clamp(0.0, 1.0);

        let strike_lightning = self.step_lightning(draw_range);

        WeatherStep {
            rain_started: !prev_raining && self.raining,
            rain_ended: prev_raining && !self.raining,
            rain_level_changed: (self.rain_level != prev_rain_level).then_some(self.rain_level),
            thunder_level_changed: (self.thunder_level != prev_thunder_level)
                .then_some(self.thunder_level),
            strike_lightning,
        }
    }

    fn advance_timers(&mut self, draw_range: &mut impl FnMut(u32, u32) -> u32) {
        if self.clear_ticks > 0 {
            self.clear_ticks -= 1;
            self.raining = false;
            self.thundering = false;
            if self.clear_ticks == 0 {
                self.rain_ticks = 0;
                self.thunder_ticks = 0;
            }
            return;
        }

        if self.thunder_ticks > 0 {
            self.thunder_ticks -= 1;
            if self.thunder_ticks == 0 {
                self.thundering = !self.thundering;
                self.thunder_ticks = if self.thundering {
                    draw_range(THUNDER_MIN_TICKS, THUNDER_MAX_TICKS)
                } else {
                    draw_range(THUNDER_CLEAR_MIN_TICKS, THUNDER_CLEAR_MAX_TICKS)
                };
            }
        } else {
            self.thunder_ticks = if self.thundering {
                draw_range(THUNDER_MIN_TICKS, THUNDER_MAX_TICKS)
            } else {
                draw_range(THUNDER_CLEAR_MIN_TICKS, THUNDER_CLEAR_MAX_TICKS)
            };
        }

        if self.rain_ticks > 0 {
            self.rain_ticks -= 1;
            if self.rain_ticks == 0 {
                self.raining = !self.raining;
                self.rain_ticks = if self.raining {
                    draw_range(RAIN_MIN_TICKS, RAIN_MAX_TICKS)
                } else {
                    draw_range(CLEAR_MIN_TICKS, CLEAR_MAX_TICKS)
                };
            }
        } else {
            self.rain_ticks = if self.raining {
                draw_range(RAIN_MIN_TICKS, RAIN_MAX_TICKS)
            } else {
                draw_range(CLEAR_MIN_TICKS, CLEAR_MAX_TICKS)
            };
        }
    }

    fn step_lightning(&mut self, draw_range: &mut impl FnMut(u32, u32) -> u32) -> bool {
        if !self.raining || !self.thundering || self.lightning_interval_ticks == 0 {
            return false;
        }
        if self.lightning_cooldown_ticks > 1 {
            self.lightning_cooldown_ticks -= 1;
            return false;
        }
        let min_cd = (self.lightning_interval_ticks / 2).max(1);
        let max_cd = self.lightning_interval_ticks.max(min_cd);
        self.lightning_cooldown_ticks = draw_range(min_cd, max_cd);
        true
    }
}
