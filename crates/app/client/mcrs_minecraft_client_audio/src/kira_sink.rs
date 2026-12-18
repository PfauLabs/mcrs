use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::thread;
use std::time::Duration;

use flume::{Receiver, Sender};
use glam::{DVec3, Vec3};
use kira::sound::PlaybackState;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Easing, Panning, PlaybackRate,
    StartTime, Tween,
};
use mcrs_minecraft_client_jar::LocalAssetIndex;
use mcrs_minecraft_client_options::SoundVolumes;

use crate::catalog::{ResolvedSound, SoundCatalog};
use crate::sink::{AmbientSlot, AudioSink, PlaySoundRequest};
use crate::spatial::{
    category_volume, clamp_pitch, effective_gain, gain_to_decibels, stereo_panning,
};

const MAX_CACHED_CLIPS: usize = 128;
const MAX_PENDING_PLAYS: usize = 64;
const WORKER_CHANNEL_CAPACITY: usize = 64;
const AMBIENT_FADE_MS: u64 = 180;
const AMBIENT_GAIN_EPSILON: f32 = 0.01;
const MIN_AMBIENT_GAIN: f32 = 0.001;

#[must_use]
pub fn decode_ogg_bytes(bytes: &[u8]) -> Option<StaticSoundData> {
    StaticSoundData::from_cursor(Cursor::new(bytes.to_vec())).ok()
}

struct DecodedClip {
    asset_path: String,
    data: Option<StaticSoundData>,
}

enum CachedClip {
    Ready(Box<StaticSoundData>),
    Missing,
}

struct ClipEntry {
    clip: CachedClip,
    last_used: u64,
}

struct ClipCache {
    entries: HashMap<String, ClipEntry>,
    capacity: usize,
    clock: u64,
}

impl ClipCache {
    fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            capacity: capacity.max(1),
            clock: 0,
        }
    }

    fn get(&mut self, key: &str) -> Option<&CachedClip> {
        self.clock = self.clock.wrapping_add(1);
        let tick = self.clock;
        self.entries.get_mut(key).map(|entry| {
            entry.last_used = tick;
            &entry.clip
        })
    }

    fn insert(&mut self, key: String, clip: CachedClip) {
        self.clock = self.clock.wrapping_add(1);
        let tick = self.clock;
        if !self.entries.contains_key(&key)
            && self.entries.len() >= self.capacity
            && let Some(evict_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(entry_key, _)| entry_key.clone())
        {
            self.entries.remove(&evict_key);
        }
        self.entries.insert(
            key,
            ClipEntry {
                clip,
                last_used: tick,
            },
        );
    }
}

struct PendingPlay {
    asset_path: String,
    gain: f32,
    pan: f32,
    pitch: f32,
}

#[derive(Default)]
struct AmbientLoopState {
    event: Option<String>,
    asset_path: Option<String>,
    desired_gain: f32,
    applied_gain: f32,
    handle: Option<StaticSoundHandle>,
}

pub struct KiraAudioSink {
    manager: Option<AudioManager<DefaultBackend>>,
    catalog: SoundCatalog,
    volumes: SoundVolumes,
    listener_pos: DVec3,
    listener_forward: Vec3,
    listener_up: Vec3,
    cache: ClipCache,
    in_flight: HashSet<String>,
    pending_plays: VecDeque<PendingPlay>,
    ambient: [AmbientLoopState; 2],
    decode_tx: Option<Sender<String>>,
    decode_rx: Option<Receiver<DecodedClip>>,
}

impl KiraAudioSink {
    #[must_use]
    pub fn new(assets: Option<LocalAssetIndex>) -> Self {
        let has_assets = assets.is_some();
        let manager = match AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
            Ok(manager) => Some(manager),
            Err(error) => {
                bevy::log::warn!("client audio backend failed to initialize: {error}");
                None
            }
        };
        let sink = Self::build(manager, assets);
        bevy::log::info!(
            available = sink.is_available(),
            has_assets,
            catalog_events = sink.catalog.len(),
            "client audio initialized"
        );
        sink
    }

    #[must_use]
    pub fn headless(assets: Option<LocalAssetIndex>) -> Self {
        Self::build(None, assets)
    }

    fn build(
        manager: Option<AudioManager<DefaultBackend>>,
        assets: Option<LocalAssetIndex>,
    ) -> Self {
        let catalog = SoundCatalog::from_asset_index(assets.as_ref());
        let (decode_tx, decode_rx) = if manager.is_some() {
            if let Some(index) = assets {
                spawn_decode_worker(index)
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        Self {
            manager,
            catalog,
            volumes: SoundVolumes::default(),
            listener_pos: DVec3::ZERO,
            listener_forward: Vec3::NEG_Z,
            listener_up: Vec3::Y,
            cache: ClipCache::new(MAX_CACHED_CLIPS),
            in_flight: HashSet::new(),
            pending_plays: VecDeque::new(),
            ambient: [AmbientLoopState::default(), AmbientLoopState::default()],
            decode_tx,
            decode_rx,
        }
    }

    fn request_decode(&mut self, asset_path: &str) -> bool {
        if self.in_flight.contains(asset_path) {
            return true;
        }
        let Some(tx) = &self.decode_tx else {
            return false;
        };
        if tx.try_send(asset_path.to_owned()).is_ok() {
            self.in_flight.insert(asset_path.to_owned());
            return true;
        }
        false
    }

    fn enqueue_pending_play(&mut self, asset_path: String, gain: f32, pan: f32, pitch: f32) {
        if !self.request_decode(&asset_path) {
            return;
        }
        if self.pending_plays.len() >= MAX_PENDING_PLAYS {
            self.pending_plays.pop_front();
        }
        self.pending_plays.push_back(PendingPlay {
            asset_path,
            gain,
            pan,
            pitch,
        });
    }

    fn play_decoded(&mut self, data: &StaticSoundData, gain: f32, pan: f32, pitch: f32) {
        let Some(manager) = &mut self.manager else {
            return;
        };
        if gain <= 0.0 {
            return;
        }
        let sound = data
            .volume(Decibels(gain_to_decibels(gain)))
            .panning(Panning(pan.clamp(-1.0, 1.0)))
            .playback_rate(PlaybackRate(f64::from(clamp_pitch(pitch))));
        let _ = manager.play(sound);
    }

    fn start_ambient_if_ready(&mut self, slot: AmbientSlot) {
        let Some(state) = self.ambient.get(slot.index()) else {
            return;
        };
        if state.handle.is_some() || state.desired_gain <= MIN_AMBIENT_GAIN {
            return;
        }
        let Some(asset_path) = state.asset_path.clone() else {
            return;
        };
        let desired_gain = state.desired_gain;
        let data = match self.cache.get(&asset_path) {
            Some(CachedClip::Ready(data)) => Some((**data).clone()),
            Some(CachedClip::Missing) => None,
            None => {
                let _ = self.request_decode(&asset_path);
                return;
            }
        };
        let Some(data) = data else {
            return;
        };
        let Some(manager) = &mut self.manager else {
            return;
        };
        let looping = data.loop_region(..).volume(Decibels::SILENCE);
        if let Ok(mut handle) = manager.play(looping) {
            handle.set_volume(
                Decibels(gain_to_decibels(desired_gain)),
                fade_tween(AMBIENT_FADE_MS),
            );
            if let Some(slot_state) = self.ambient.get_mut(slot.index()) {
                slot_state.handle = Some(handle);
                slot_state.applied_gain = desired_gain;
            }
        }
    }

    fn resolve_request(
        &self,
        request: &PlaySoundRequest,
    ) -> Option<(ResolvedSound, f32, f32, f32)> {
        let cat_gain = category_volume(&self.volumes, request.category);
        if cat_gain <= 0.0 || !request.volume.is_finite() || request.volume <= 0.0 {
            return None;
        }
        let resolved = self.catalog.resolve(&request.event, request.seed)?;
        let combined_volume = request.volume * resolved.volume;
        let combined_pitch = clamp_pitch(request.pitch * resolved.pitch);
        let fixed_range = request.fixed_range.or(resolved.attenuation_distance);
        let (gain, pan) = match request.position {
            Some(pos) => {
                let distance = self.listener_pos.distance(pos);
                let gain = effective_gain(combined_volume, cat_gain, distance, fixed_range, true);
                let pan = stereo_panning(
                    self.listener_pos,
                    self.listener_forward,
                    self.listener_up,
                    pos,
                );
                (gain, pan)
            }
            None => (
                effective_gain(combined_volume, cat_gain, 0.0, fixed_range, false),
                0.0,
            ),
        };
        (gain > 0.0).then_some((resolved, gain, pan, combined_pitch))
    }
}

impl AudioSink for KiraAudioSink {
    fn play_sound(&mut self, request: PlaySoundRequest) {
        if self.manager.is_none() {
            return;
        }
        let Some((resolved, gain, pan, pitch)) = self.resolve_request(&request) else {
            return;
        };
        let cached = match self.cache.get(&resolved.asset_path) {
            Some(CachedClip::Ready(data)) => Some(Some((**data).clone())),
            Some(CachedClip::Missing) => Some(None),
            None => None,
        };
        match cached {
            Some(Some(data)) => self.play_decoded(&data, gain, pan, pitch),
            Some(None) => {}
            None => self.enqueue_pending_play(resolved.asset_path, gain, pan, pitch),
        }
    }

    fn update_listener(&mut self, position: DVec3, forward: Vec3, up: Vec3) {
        if position.is_finite() {
            self.listener_pos = position;
        }
        if forward.is_finite() && forward.length_squared() > 1.0e-6 {
            self.listener_forward = forward.normalize();
        }
        if up.is_finite() && up.length_squared() > 1.0e-6 {
            self.listener_up = up.normalize();
        }
    }

    fn set_ambient_loop(&mut self, slot: AmbientSlot, event: Option<&str>, gain: f32) {
        if self.manager.is_none() {
            return;
        }
        let target_gain = if gain.is_finite() {
            gain.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let should_stop = event.is_none() || target_gain <= MIN_AMBIENT_GAIN;
        if should_stop {
            if let Some(state) = self.ambient.get_mut(slot.index()) {
                if let Some(mut handle) = state.handle.take() {
                    handle.stop(fade_tween(AMBIENT_FADE_MS));
                }
                state.event = None;
                state.asset_path = None;
                state.desired_gain = 0.0;
                state.applied_gain = 0.0;
            }
            return;
        }
        let Some(event_name) = event else {
            return;
        };
        let event_changed = self
            .ambient
            .get(slot.index())
            .is_none_or(|state| state.event.as_deref() != Some(event_name));
        if event_changed {
            let resolved_path = self
                .catalog
                .resolve(event_name, slot.index() as i64)
                .map(|resolved| resolved.asset_path);
            if let Some(state) = self.ambient.get_mut(slot.index()) {
                if let Some(mut handle) = state.handle.take() {
                    handle.stop(fade_tween(AMBIENT_FADE_MS));
                }
                state.event = Some(event_name.to_owned());
                state.asset_path = resolved_path;
                state.desired_gain = target_gain;
                state.applied_gain = 0.0;
            }
            self.start_ambient_if_ready(slot);
            return;
        }
        let mut needs_restart = false;
        if let Some(state) = self.ambient.get_mut(slot.index()) {
            state.desired_gain = target_gain;
            if let Some(handle) = &mut state.handle {
                if handle.state() == PlaybackState::Stopped {
                    state.handle = None;
                    needs_restart = true;
                } else if (state.applied_gain - target_gain).abs() >= AMBIENT_GAIN_EPSILON {
                    handle.set_volume(
                        Decibels(gain_to_decibels(target_gain)),
                        fade_tween(AMBIENT_FADE_MS),
                    );
                    state.applied_gain = target_gain;
                }
            } else {
                needs_restart = true;
            }
        }
        if needs_restart {
            self.start_ambient_if_ready(slot);
        }
    }

    fn is_available(&self) -> bool {
        self.manager.is_some()
    }

    fn update_volumes(&mut self, volumes: SoundVolumes) {
        self.volumes = volumes;
    }

    fn poll(&mut self) {
        let mut arrived = Vec::new();
        if let Some(rx) = &self.decode_rx {
            while let Ok(decoded) = rx.try_recv() {
                arrived.push(decoded);
            }
        }
        if arrived.is_empty() {
            return;
        }
        for decoded in arrived {
            self.in_flight.remove(&decoded.asset_path);
            let cached = match decoded.data {
                Some(data) => CachedClip::Ready(Box::new(data)),
                None => CachedClip::Missing,
            };
            self.cache.insert(decoded.asset_path.clone(), cached);
        }
        let mut remaining = VecDeque::with_capacity(self.pending_plays.len());
        let mut ready_plays = Vec::new();
        while let Some(pending) = self.pending_plays.pop_front() {
            match self.cache.get(&pending.asset_path) {
                Some(CachedClip::Ready(data)) => {
                    ready_plays.push(((**data).clone(), pending.gain, pending.pan, pending.pitch));
                }
                Some(CachedClip::Missing) => {}
                None => remaining.push_back(pending),
            }
        }
        self.pending_plays = remaining;
        for (data, gain, pan, pitch) in ready_plays {
            self.play_decoded(&data, gain, pan, pitch);
        }
        self.start_ambient_if_ready(AmbientSlot::Rain);
        self.start_ambient_if_ready(AmbientSlot::Underwater);
    }
}

fn fade_tween(duration_ms: u64) -> Tween {
    Tween {
        start_time: StartTime::Immediate,
        duration: Duration::from_millis(duration_ms),
        easing: Easing::Linear,
    }
}

fn spawn_decode_worker(
    index: LocalAssetIndex,
) -> (Option<Sender<String>>, Option<Receiver<DecodedClip>>) {
    let (req_tx, req_rx) = flume::bounded::<String>(WORKER_CHANNEL_CAPACITY);
    let (res_tx, res_rx) = flume::bounded::<DecodedClip>(WORKER_CHANNEL_CAPACITY);
    let spawned = thread::Builder::new()
        .name("mcrs-audio-decode".to_owned())
        .spawn(move || {
            while let Ok(asset_path) = req_rx.recv() {
                let data = index
                    .read_object(&asset_path)
                    .and_then(|bytes| decode_ogg_bytes(&bytes));
                if res_tx.send(DecodedClip { asset_path, data }).is_err() {
                    break;
                }
            }
        });
    match spawned {
        Ok(_) => (Some(req_tx), Some(res_rx)),
        Err(_) => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_play_drops_when_decode_channel_missing_or_full() {
        let mut without_worker = KiraAudioSink::headless(None);
        without_worker.enqueue_pending_play("minecraft/sounds/a.ogg".to_owned(), 1.0, 0.0, 1.0);
        assert!(without_worker.pending_plays.is_empty());
        assert!(without_worker.in_flight.is_empty());

        let (tx, _rx) = flume::bounded::<String>(1);
        let mut with_bounded_worker = KiraAudioSink::headless(None);
        with_bounded_worker.decode_tx = Some(tx);

        with_bounded_worker.enqueue_pending_play(
            "minecraft/sounds/a.ogg".to_owned(),
            1.0,
            0.0,
            1.0,
        );
        assert_eq!(with_bounded_worker.in_flight.len(), 1);
        assert_eq!(with_bounded_worker.pending_plays.len(), 1);

        with_bounded_worker.enqueue_pending_play(
            "minecraft/sounds/a.ogg".to_owned(),
            0.8,
            0.0,
            1.0,
        );
        assert_eq!(with_bounded_worker.in_flight.len(), 1);
        assert_eq!(with_bounded_worker.pending_plays.len(), 2);

        with_bounded_worker.enqueue_pending_play(
            "minecraft/sounds/b.ogg".to_owned(),
            1.0,
            0.0,
            1.0,
        );
        assert_eq!(with_bounded_worker.in_flight.len(), 1);
        assert_eq!(with_bounded_worker.pending_plays.len(), 2);
        assert!(
            !with_bounded_worker
                .in_flight
                .contains("minecraft/sounds/b.ogg")
        );
    }
}
