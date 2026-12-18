mod bindings;
mod pass;
mod plugin;
mod pool;
mod textures;

pub use plugin::ParticlesPlugin;
pub use pool::{
    BlockChipSprite, MAX_PARTICLES, Particle, ParticleKind, ParticlePool, ParticlePriority,
    ParticleSettings, block_chip_sprite_from_info, spawn_block_break_chips, spawn_block_hit_chips,
    spawn_crit, spawn_damage_indicator, spawn_flame, spawn_poof, spawn_rain_splash, spawn_smoke,
    spawn_sweep, spawn_underwater_bubble, spawn_water_splash,
};
pub use textures::{
    PARTICLE_TEXTURE_COUNT, PARTICLE_TEXTURE_PATHS, ParticleTexture, ParticleTextures,
    load_particle_textures,
};
