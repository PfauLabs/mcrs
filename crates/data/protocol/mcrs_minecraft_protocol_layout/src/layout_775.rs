use crate::entity_data::EntityDataTable;
use crate::entity_data::EntityDataValue;
use crate::entity_data::IdValue;
use crate::particle::ParticleForm;
use crate::particle::ParticleOptions;
use crate::particle::ParticleTable;

pub const LEVEL_PARTICLES_HEAD_775: usize = 46;

pub const PARTICLES_775: ParticleTable = ParticleTable::new(&[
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
        id: 105,
        options: ParticleOptions::VarInt,
    },
    ParticleForm {
        id: 111,
        options: ParticleOptions::BlockState,
    },
    ParticleForm {
        id: 115,
        options: ParticleOptions::BlockState,
    },
]);

pub const ENTITY_DATA_775: EntityDataTable = EntityDataTable::new(&[
    EntityDataValue::Fixed(1),
    EntityDataValue::VarInt,
    EntityDataValue::VarLong,
    EntityDataValue::Fixed(4),
    EntityDataValue::String,
    EntityDataValue::Text,
    EntityDataValue::OptionalText,
    EntityDataValue::Id(IdValue::Stack),
    EntityDataValue::Fixed(1),
    EntityDataValue::Fixed(12),
    EntityDataValue::Fixed(8),
    EntityDataValue::OptionalFixed(8),
    EntityDataValue::VarInt,
    EntityDataValue::OptionalFixed(16),
    EntityDataValue::Id(IdValue::BlockState),
    EntityDataValue::Id(IdValue::OptionalBlockState),
    EntityDataValue::Id(IdValue::Particle),
    EntityDataValue::Particles,
    EntityDataValue::VarInts(3),
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::OptionalGlobalPos,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::VarInt,
    EntityDataValue::Fixed(12),
    EntityDataValue::Fixed(16),
    EntityDataValue::Id(IdValue::Profile),
    EntityDataValue::VarInt,
]);
