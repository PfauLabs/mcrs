use bevy::math::DVec3;
use bevy::prelude::Resource;
use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
use mcrs_minecraft_item_model::item_model_context::{
    CompassTargetPos, HolderContext, ItemModelContext, NeedleFilter, TickingState, mod_pos,
};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};

const TIME_DECAY: f32 = 0.9;
const COMPASS_DECAY: f32 = 0.8;
const INITIAL_RNG_STATE: u64 = 0x9e37_79b9_7f4a_7c15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicTickInput {
    pub position: DVec3,
    pub yaw_deg: f32,
    pub ticking: TickingState,
    pub game_time: i64,
    pub sun_angle_turns: f32,
    pub moon_phase_turns: f32,
}

#[derive(Clone, Debug, Default)]
struct StoredTarget {
    dimension: Option<ResourceLocationBuf>,
    pos: Option<[i32; 3]>,
}

impl StoredTarget {
    fn get(&self) -> Option<CompassTargetPos<'_>> {
        let pos = self.pos?;
        let dimension = self.dimension.as_ref()?.as_location();
        Some(CompassTargetPos { dimension, pos })
    }

    fn set(&mut self, target: Option<CompassTargetPos<'_>>) {
        match target {
            Some(target) => {
                if self
                    .dimension
                    .as_ref()
                    .map(ResourceLocationBuf::as_location)
                    != Some(target.dimension)
                {
                    self.dimension = Some(target.dimension.to_buf());
                }
                self.pos = Some(target.pos);
            }
            None => {
                self.pos = None;
            }
        }
    }

    fn clear(&mut self) {
        self.pos = None;
    }
}

#[derive(Resource, Clone, Debug)]
pub struct DynamicIconContext {
    active: bool,
    dimension: Option<ResourceLocationBuf>,
    position: DVec3,
    yaw_deg: f32,
    spawn: StoredTarget,
    recovery: StoredTarget,
    ticking: TickingState,
    sun_angle_turns: f32,
    moon_phase_turns: f32,
    time_random: f32,
    compass_random: f32,
    last_game_time: Option<i64>,
    daytime: NeedleFilter,
    moon_phase: NeedleFilter,
    wobbled_time_random: NeedleFilter,
    compass_aim: NeedleFilter,
    compass_spin: NeedleFilter,
    rng: u64,
}

impl Default for DynamicIconContext {
    fn default() -> Self {
        Self {
            active: false,
            dimension: None,
            position: DVec3::ZERO,
            yaw_deg: 0.0,
            spawn: StoredTarget::default(),
            recovery: StoredTarget::default(),
            ticking: TickingState::Running,
            sun_angle_turns: 0.0,
            moon_phase_turns: 0.0,
            time_random: 0.0,
            compass_random: 0.0,
            last_game_time: None,
            daytime: NeedleFilter::default(),
            moon_phase: NeedleFilter::default(),
            wobbled_time_random: NeedleFilter::default(),
            compass_aim: NeedleFilter::default(),
            compass_spin: NeedleFilter::default(),
            rng: INITIAL_RNG_STATE,
        }
    }
}

impl DynamicIconContext {
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    #[must_use]
    pub fn dimension(&self) -> Option<ResourceLocation<'_>> {
        self.dimension
            .as_ref()
            .map(ResourceLocationBuf::as_location)
    }

    #[must_use]
    pub fn spawn(&self) -> Option<CompassTargetPos<'_>> {
        self.spawn.get()
    }

    #[must_use]
    pub fn recovery(&self) -> Option<CompassTargetPos<'_>> {
        self.recovery.get()
    }

    pub fn set_dimension(&mut self, dimension: ResourceLocation<'_>) {
        if self.dimension() != Some(dimension) {
            self.dimension = Some(dimension.to_buf());
        }
    }

    pub fn set_spawn(&mut self, spawn: Option<CompassTargetPos<'_>>) {
        self.spawn.set(spawn);
    }

    pub fn set_recovery(&mut self, recovery: Option<CompassTargetPos<'_>>) {
        self.recovery.set(recovery);
    }

    #[must_use]
    pub fn needs_tick_update(&self, input: DynamicTickInput) -> bool {
        !self.active
            || self.position != input.position
            || self.yaw_deg != input.yaw_deg
            || self.ticking != input.ticking
            || self.last_game_time != Some(input.game_time)
            || self.sun_angle_turns != input.sun_angle_turns
            || self.moon_phase_turns != input.moon_phase_turns
    }

    pub fn apply_tick(&mut self, input: DynamicTickInput) {
        self.active = true;
        self.position = input.position;
        self.yaw_deg = input.yaw_deg;
        self.ticking = input.ticking;
        self.sun_angle_turns = input.sun_angle_turns;
        self.moon_phase_turns = input.moon_phase_turns;
        let tick_advanced = self.last_game_time != Some(input.game_time);
        self.last_game_time = Some(input.game_time);
        if tick_advanced {
            self.time_random = self.next_unit_f32();
            self.compass_random = self.next_unit_f32();
            self.daytime
                .step(input.game_time, input.sun_angle_turns, TIME_DECAY);
            self.moon_phase
                .step(input.game_time, input.moon_phase_turns, TIME_DECAY);
            self.wobbled_time_random
                .step(input.game_time, self.time_random, TIME_DECAY);
            self.compass_spin
                .step(input.game_time, self.compass_random, COMPASS_DECAY);
        }
        if input.ticking == TickingState::Running {
            let yaw_turns = mod_pos(input.yaw_deg / 360.0, 1.0);
            let aim = 0.5 - (yaw_turns - 0.25);
            self.compass_aim.step(input.game_time, aim, COMPASS_DECAY);
        }
    }

    #[must_use]
    pub fn preview_context(&self) -> ItemModelContext<'_> {
        ItemModelContext::with_dimension(
            DisplayContext::Gui,
            self.active.then(|| self.dimension()).flatten(),
        )
    }

    #[must_use]
    pub fn context(&self, seed: i32) -> ItemModelContext<'_> {
        let Some(dimension) = self.active.then(|| self.dimension()).flatten() else {
            return ItemModelContext::new(DisplayContext::Gui);
        };
        ItemModelContext::with_holder(
            DisplayContext::Gui,
            dimension,
            HolderContext {
                position: self.position,
                yaw_deg: self.yaw_deg,
                spawn: self.spawn(),
                recovery: self.recovery(),
                ticking: self.ticking,
                sun_angle_turns: self.sun_angle_turns,
                moon_phase_turns: self.moon_phase_turns,
                time_random: self.time_random,
                compass_random: self.compass_random,
                wobbled_daytime: self.daytime.value(),
                wobbled_moon_phase: self.moon_phase.value(),
                wobbled_time_random: self.wobbled_time_random.value(),
                wobbled_aim: self.compass_aim.value(),
                wobbled_spin: self.compass_spin.value(),
                seed,
            },
        )
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.dimension = None;
        self.position = DVec3::ZERO;
        self.yaw_deg = 0.0;
        self.spawn.clear();
        self.recovery.clear();
        self.ticking = TickingState::Running;
        self.sun_angle_turns = 0.0;
        self.moon_phase_turns = 0.0;
        self.time_random = 0.0;
        self.compass_random = 0.0;
        self.last_game_time = None;
        self.daytime.reset();
        self.moon_phase.reset();
        self.wobbled_time_random.reset();
        self.compass_aim.reset();
        self.compass_spin.reset();
    }

    fn next_unit_f32(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 40) as f32) * (1.0 / 16_777_216.0)
    }
}
