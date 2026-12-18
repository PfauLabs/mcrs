mod encode;
mod plugin;

pub use encode::{
    BlockSoundKind, EVENT_GENERIC_DEATH, EVENT_GENERIC_HURT, EVENT_LIGHTNING_IMPACT,
    EVENT_LIGHTNING_THUNDER, EVENT_PLAYER_DEATH, EVENT_PLAYER_HURT, LIGHTNING_IMPACT_VOLUME,
    LIGHTNING_THUNDER_VOLUME, VANILLA_HEARING_BASE, block_sound, encode_sound, hearing_range,
    sound_holder_for,
};
pub use plugin::{DimensionSoundPlugin, SoundEmitSet, VanillaSoundPlugin};
