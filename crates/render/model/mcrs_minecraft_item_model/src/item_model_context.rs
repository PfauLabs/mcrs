use bevy::math::DVec3;
use mcrs_minecraft_resource::ResourceLocation;

use crate::item_model_asset::DisplayContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompassTargetPos<'a> {
    pub dimension: ResourceLocation<'a>,
    pub pos: [i32; 3],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TickingState {
    #[default]
    Running,
    Frozen,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HolderContext<'a> {
    pub position: DVec3,
    pub yaw_deg: f32,
    pub spawn: Option<CompassTargetPos<'a>>,
    pub recovery: Option<CompassTargetPos<'a>>,
    pub ticking: TickingState,
    pub sun_angle_turns: f32,
    pub moon_phase_turns: f32,
    pub time_random: f32,
    pub compass_random: f32,
    pub wobbled_daytime: f32,
    pub wobbled_moon_phase: f32,
    pub wobbled_time_random: f32,
    pub wobbled_aim: f32,
    pub wobbled_spin: f32,
    pub seed: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ItemModelContext<'a> {
    pub display: DisplayContext,
    pub dimension: Option<ResourceLocation<'a>>,
    pub holder: Option<HolderContext<'a>>,
}

impl ItemModelContext<'static> {
    #[must_use]
    pub const fn new(display: DisplayContext) -> Self {
        Self {
            display,
            dimension: None,
            holder: None,
        }
    }
}

impl<'a> ItemModelContext<'a> {
    #[must_use]
    pub const fn with_dimension(
        display: DisplayContext,
        dimension: Option<ResourceLocation<'a>>,
    ) -> Self {
        Self {
            display,
            dimension,
            holder: None,
        }
    }

    #[must_use]
    pub const fn with_holder(
        display: DisplayContext,
        dimension: ResourceLocation<'a>,
        holder: HolderContext<'a>,
    ) -> Self {
        Self {
            display,
            dimension: Some(dimension),
            holder: Some(holder),
        }
    }
}

#[must_use]
pub fn mod_pos(a: f32, m: f32) -> f32 {
    ((a % m) + m) % m
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NeedleFilter {
    value: f32,
    velocity: f32,
    last_tick: i64,
}

impl NeedleFilter {
    pub fn step(&mut self, game_time: i64, target: f32, decay: f32) -> f32 {
        if self.last_tick != game_time {
            self.last_tick = game_time;
            let delta = mod_pos(target - self.value + 0.5, 1.0) - 0.5;
            self.velocity = (self.velocity + delta * 0.1) * decay;
            self.value = mod_pos(self.value + self.velocity, 1.0);
        }
        self.value
    }

    #[must_use]
    pub const fn value(self) -> f32 {
        self.value
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
