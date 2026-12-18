use bevy::prelude::Resource;
use glam::{DVec3, Vec3};
use mcrs_minecraft_client_options::{SoundCategory, SoundVolumes};

use crate::spatial::category_volume;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AmbientSlot {
    Rain,
    Underwater,
}

impl AmbientSlot {
    #[must_use]
    pub const fn category(self) -> SoundCategory {
        match self {
            Self::Rain => SoundCategory::Weather,
            Self::Underwater => SoundCategory::Ambient,
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Rain => 0,
            Self::Underwater => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaySoundRequest {
    pub event: String,
    pub category: SoundCategory,
    pub position: Option<DVec3>,
    pub volume: f32,
    pub pitch: f32,
    pub fixed_range: Option<f32>,
    pub seed: i64,
}

pub trait AudioSink: Send + Sync + 'static {
    fn play_sound(&mut self, request: PlaySoundRequest);
    fn update_listener(&mut self, position: DVec3, forward: Vec3, up: Vec3);
    fn set_ambient_loop(&mut self, slot: AmbientSlot, event: Option<&str>, gain: f32);
    fn is_available(&self) -> bool;

    fn update_volumes(&mut self, _volumes: SoundVolumes) {}
    fn poll(&mut self) {}
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoopAudioSink;

impl AudioSink for NoopAudioSink {
    fn play_sound(&mut self, _request: PlaySoundRequest) {}

    fn update_listener(&mut self, _position: DVec3, _forward: Vec3, _up: Vec3) {}

    fn set_ambient_loop(&mut self, _slot: AmbientSlot, _event: Option<&str>, _gain: f32) {}

    fn is_available(&self) -> bool {
        false
    }
}

#[derive(Resource)]
pub struct AudioEngine {
    sink: Box<dyn AudioSink>,
    volumes: SoundVolumes,
    next_seed: i64,
}

impl AudioEngine {
    #[must_use]
    pub fn with_sink(sink: impl AudioSink) -> Self {
        Self {
            sink: Box::new(sink),
            volumes: SoundVolumes::default(),
            next_seed: 1,
        }
    }

    #[must_use]
    pub fn noop() -> Self {
        Self::with_sink(NoopAudioSink)
    }

    #[must_use]
    pub fn discover() -> Self {
        #[cfg(target_family = "wasm")]
        {
            Self::noop()
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let index = mcrs_minecraft_client_jar::LocalAssetIndex::discover();
            let sink = crate::kira_sink::KiraAudioSink::new(index);
            if sink.is_available() {
                Self::with_sink(sink)
            } else {
                Self::noop()
            }
        }
    }

    #[must_use]
    pub fn is_available(&self) -> bool {
        self.sink.is_available()
    }

    #[must_use]
    pub fn volumes(&self) -> SoundVolumes {
        self.volumes
    }

    pub fn update_volumes(&mut self, volumes: SoundVolumes) {
        self.volumes = volumes;
        self.sink.update_volumes(volumes);
    }

    pub fn update_listener(&mut self, position: DVec3, forward: Vec3, up: Vec3) {
        self.sink.update_listener(position, forward, up);
    }

    pub fn play_sound(&mut self, request: PlaySoundRequest) {
        if category_volume(&self.volumes, request.category) <= 0.0
            || !request.volume.is_finite()
            || request.volume <= 0.0
        {
            return;
        }
        self.sink.play_sound(request);
    }

    pub fn set_ambient_loop(&mut self, slot: AmbientSlot, event: Option<&str>, gain: f32) {
        let effective = if gain.is_finite() && gain > 0.0 {
            gain * category_volume(&self.volumes, slot.category())
        } else {
            0.0
        };
        if effective <= 0.0 {
            self.sink.set_ambient_loop(slot, None, 0.0);
        } else {
            self.sink.set_ambient_loop(slot, event, effective);
        }
    }

    pub fn poll(&mut self) {
        self.sink.poll();
    }

    pub fn next_seed(&mut self) -> i64 {
        let seed = self.next_seed;
        self.next_seed = self.next_seed.wrapping_add(0x4f1b_bcdc_bfa5_4005);
        seed
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::discover()
    }
}
