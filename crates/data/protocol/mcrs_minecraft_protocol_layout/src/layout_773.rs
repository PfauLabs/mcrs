use crate::particle::ParticleForm;
use crate::particle::ParticleOptions;
use crate::particle::ParticleTable;

pub const LEVEL_PARTICLES_HEAD_773: usize = 46;

pub const PARTICLES_773: ParticleTable = ParticleTable::new(&[
    ParticleForm {
        id: 1,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 2,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 8,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 14,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 15,
        options: ParticleOptions::Fixed(12),
    },
    ParticleForm {
        id: 16,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 21,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 29,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 36,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 38,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 42,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 46,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 47,
        options: ParticleOptions::Stack,
    },
    ParticleForm {
        id: 48,
        options: ParticleOptions::Vibration,
    },
    ParticleForm {
        id: 49,
        options: ParticleOptions::Trail,
    },
    ParticleForm {
        id: 103,
        options: ParticleOptions::VarInt,
    },
    ParticleForm {
        id: 109,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 113,
        options: ParticleOptions::BlockState,
    },
]);
