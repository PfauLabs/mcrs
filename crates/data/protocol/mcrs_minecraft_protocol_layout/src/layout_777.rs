use crate::entity_data::EntityDataTable;
use crate::layout_775::ENTITY_DATA_775;
use crate::particle::ParticleForm;
use crate::particle::ParticleOptions;
use crate::particle::ParticleTable;

pub const ENTITY_DATA_777: EntityDataTable = ENTITY_DATA_775;

pub const PARTICLES_777: ParticleTable = ParticleTable::new(&[
    ParticleForm {
        id: 1,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 2,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 7,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 8,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 9,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 10,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 15,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 21,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 22,
        options: ParticleOptions::Fixed(12),
    },
    ParticleForm {
        id: 23,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 28,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 36,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 46,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 48,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 52,
        options: ParticleOptions::Fixed(4),
    },
    ParticleForm {
        id: 56,
        options: ParticleOptions::Fixed(8),
    },
    ParticleForm {
        id: 57,
        options: ParticleOptions::Stack,
    },
    ParticleForm {
        id: 58,
        options: ParticleOptions::Vibration,
    },
    ParticleForm {
        id: 59,
        options: ParticleOptions::Trail,
    },
    ParticleForm {
        id: 115,
        options: ParticleOptions::VarInt,
    },
    ParticleForm {
        id: 121,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 125,
        options: ParticleOptions::BlockState,
    },
]);
