use glam::{DVec3, Vec3};
use mcrs_minecraft_client_options::{SoundCategory, SoundVolumes};
use mcrs_minecraft_protocol_clientbound::sound::SoundSource;

pub const VANILLA_ATTENUATION_BASE: f64 = 16.0;
pub const SILENCE_DB: f32 = -60.0;
pub const MIN_AUDIBLE_GAIN: f32 = 1.0e-4;
pub const MIN_PITCH: f32 = 0.5;
pub const MAX_PITCH: f32 = 2.0;

#[must_use]
pub const fn sound_category_of(source: SoundSource) -> SoundCategory {
    match source {
        SoundSource::Master | SoundSource::Voice | SoundSource::Ui => SoundCategory::Master,
        SoundSource::Music => SoundCategory::Music,
        SoundSource::Records => SoundCategory::Records,
        SoundSource::Weather => SoundCategory::Weather,
        SoundSource::Blocks => SoundCategory::Blocks,
        SoundSource::Hostile => SoundCategory::Hostile,
        SoundSource::Neutral => SoundCategory::Neutral,
        SoundSource::Players => SoundCategory::Players,
        SoundSource::Ambient => SoundCategory::Ambient,
    }
}

#[must_use]
pub fn category_volume(volumes: &SoundVolumes, category: SoundCategory) -> f32 {
    let master = sanitize_unit(volumes.master);
    if master <= 0.0 {
        return 0.0;
    }
    match category {
        SoundCategory::Master => master,
        other => master * sanitize_unit(volumes.get(other)),
    }
}

#[must_use]
pub fn attenuation_distance(volume: f32) -> f64 {
    if !volume.is_finite() {
        return VANILLA_ATTENUATION_BASE;
    }
    VANILLA_ATTENUATION_BASE * f64::from(volume.max(1.0))
}

#[must_use]
pub fn distance_attenuation(distance: f64, rolloff: f64) -> f32 {
    if !distance.is_finite() || !rolloff.is_finite() || rolloff <= 0.0 {
        return 0.0;
    }
    if distance <= 0.0 {
        return 1.0;
    }
    (1.0 - (distance / rolloff)).clamp(0.0, 1.0) as f32
}

#[must_use]
pub fn effective_gain(
    volume: f32,
    category_gain: f32,
    distance: f64,
    fixed_range: Option<f32>,
    positional: bool,
) -> f32 {
    if !volume.is_finite() || !category_gain.is_finite() || volume <= 0.0 || category_gain <= 0.0 {
        return 0.0;
    }
    let base_gain = volume.min(1.0) * category_gain.clamp(0.0, 1.0);
    if !positional {
        return base_gain.clamp(0.0, 1.0);
    }
    let rolloff = match fixed_range {
        Some(range) if range.is_finite() && range > 0.0 => f64::from(range),
        _ => attenuation_distance(volume),
    };
    (base_gain * distance_attenuation(distance, rolloff)).clamp(0.0, 1.0)
}

#[must_use]
pub fn stereo_panning(listener_pos: DVec3, forward: Vec3, up: Vec3, source_pos: DVec3) -> f32 {
    let offset = source_pos - listener_pos;
    if !offset.is_finite() || offset.length_squared() < 1.0e-8 {
        return 0.0;
    }
    let right = forward.cross(up);
    if !right.is_finite() || right.length_squared() < 1.0e-6 {
        return 0.0;
    }
    let direction = offset.normalize().as_vec3();
    direction.dot(right.normalize()).clamp(-1.0, 1.0)
}

#[must_use]
pub fn gain_to_decibels(gain: f32) -> f32 {
    if !gain.is_finite() || gain <= MIN_AUDIBLE_GAIN {
        return SILENCE_DB;
    }
    (20.0 * gain.clamp(MIN_AUDIBLE_GAIN, 2.0).log10()).max(SILENCE_DB)
}

#[must_use]
pub fn clamp_pitch(pitch: f32) -> f32 {
    if !pitch.is_finite() || pitch <= 0.0 {
        return 1.0;
    }
    pitch.clamp(MIN_PITCH, MAX_PITCH)
}

#[must_use]
fn sanitize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
