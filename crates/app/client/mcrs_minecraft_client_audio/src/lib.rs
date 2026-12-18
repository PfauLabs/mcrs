mod block_sound;
mod catalog;
#[cfg(not(target_family = "wasm"))]
mod kira_sink;
mod plugin;
mod reactive;
mod sink;
mod spatial;

pub use block_sound::{BlockSoundKind, ResolvedBlockSound, resolve_block_sound};
pub use catalog::{ResolvedSound, SoundCatalog, SoundEntry, SoundEntryKind, SoundEventDef};
#[cfg(not(target_family = "wasm"))]
pub use kira_sink::{KiraAudioSink, decode_ogg_bytes};
pub use plugin::ClientAudioPlugin;
pub use reactive::{
    EVENT_LIGHTNING_IMPACT, EVENT_LIGHTNING_THUNDER, EVENT_PLAYER_SPLASH,
    EVENT_PLAYER_SPLASH_HIGH_SPEED, EVENT_PLAYER_SWIM, EVENT_PLAYER_SWING, EVENT_UNDERWATER_ENTER,
    EVENT_UNDERWATER_EXIT, EVENT_UNDERWATER_LOOP, EVENT_WEATHER_RAIN, EVENT_WEATHER_RAIN_ABOVE,
    PlayerAudioSnapshot, ReactiveAudioState, step_ambient_audio, step_player_reactive_audio,
};
pub use sink::{AmbientSlot, AudioEngine, AudioSink, NoopAudioSink, PlaySoundRequest};
pub use spatial::{
    MAX_PITCH, MIN_AUDIBLE_GAIN, MIN_PITCH, SILENCE_DB, VANILLA_ATTENUATION_BASE,
    attenuation_distance, category_volume, clamp_pitch, distance_attenuation, effective_gain,
    gain_to_decibels, sound_category_of, stereo_panning,
};
