use crate::entity::MetaDataValue;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdValue {
    Stack,
    Profile,
    BlockState,
    OptionalBlockState,
    Particle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityDataValue {
    Bool,
    Fixed(usize),
    OptionalFixed(usize),
    VarInt,
    VarInts(usize),
    VarLong,
    String,
    Text,
    OptionalText,
    Compound,
    InlinePaintingVariant,
    Particles,
    OptionalGlobalPos,
    Id(IdValue),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityDataKind {
    Byte,
    VarInt,
    VarLong,
    Float,
    String,
    Text,
    OptionalText,
    Slot,
    Boolean,
    Rotations,
    BlockPos,
    OptionalBlockPos,
    Direction,
    OptionalLivingEntityReference,
    BlockState,
    OptionalBlockState,
    Particle,
    Particles,
    VillagerData,
    OptionalUnsignedInt,
    Pose,
    CatVariant,
    CatSoundVariant,
    CowVariant,
    CowSoundVariant,
    WolfVariant,
    WolfSoundVariant,
    FrogVariant,
    PigVariant,
    PigSoundVariant,
    ChickenVariant,
    ChickenSoundVariant,
    ZombieNautilusVariant,
    OptionalGlobalPos,
    PaintingVariant,
    SnifferState,
    ArmadilloState,
    CopperGolemState,
    WeatheringCopperState,
    Vec3,
    Quaternion,
    ResolvableProfile,
    HumanoidArm,
    DyeColor,
    Compound,
    InlinePaintingVariant,
}

impl EntityDataKind {
    #[must_use]
    pub const fn of(value: &MetaDataValue<'_>) -> Self {
        match value {
            MetaDataValue::Byte(_) => Self::Byte,
            MetaDataValue::VarInt(_) => Self::VarInt,
            MetaDataValue::VarLong(_) => Self::VarLong,
            MetaDataValue::Float(_) => Self::Float,
            MetaDataValue::String(_) => Self::String,
            MetaDataValue::Text(_) => Self::Text,
            MetaDataValue::OptionalText(_) => Self::OptionalText,
            MetaDataValue::Slot(_) => Self::Slot,
            MetaDataValue::Boolean(_) => Self::Boolean,
            MetaDataValue::Rotations(_) => Self::Rotations,
            MetaDataValue::BlockPos(_) => Self::BlockPos,
            MetaDataValue::OptionalBlockPos(_) => Self::OptionalBlockPos,
            MetaDataValue::Direction(_) => Self::Direction,
            MetaDataValue::OptionalLivingEntityReference(_) => Self::OptionalLivingEntityReference,
            MetaDataValue::BlockState(_) => Self::BlockState,
            MetaDataValue::OptionalBlockState(_) => Self::OptionalBlockState,
            MetaDataValue::Particle => Self::Particle,
            MetaDataValue::Particles => Self::Particles,
            MetaDataValue::VillagerData(_) => Self::VillagerData,
            MetaDataValue::OptionalUnsignedInt(_) => Self::OptionalUnsignedInt,
            MetaDataValue::Pose(_) => Self::Pose,
            MetaDataValue::CatVariant(_) => Self::CatVariant,
            MetaDataValue::CatSoundVariant(_) => Self::CatSoundVariant,
            MetaDataValue::CowVariant(_) => Self::CowVariant,
            MetaDataValue::CowSoundVariant(_) => Self::CowSoundVariant,
            MetaDataValue::WolfVariant(_) => Self::WolfVariant,
            MetaDataValue::WolfSoundVariant(_) => Self::WolfSoundVariant,
            MetaDataValue::FrogVariant(_) => Self::FrogVariant,
            MetaDataValue::PigVariant(_) => Self::PigVariant,
            MetaDataValue::PigSoundVariant(_) => Self::PigSoundVariant,
            MetaDataValue::ChickenVariant(_) => Self::ChickenVariant,
            MetaDataValue::ChickenSoundVariant(_) => Self::ChickenSoundVariant,
            MetaDataValue::ZombieNautilusVariant(_) => Self::ZombieNautilusVariant,
            MetaDataValue::OptionalGlobalPos(_) => Self::OptionalGlobalPos,
            MetaDataValue::PaintingVariant(_) => Self::PaintingVariant,
            MetaDataValue::SnifferState(_) => Self::SnifferState,
            MetaDataValue::ArmadilloState(_) => Self::ArmadilloState,
            MetaDataValue::CopperGolemState(_) => Self::CopperGolemState,
            MetaDataValue::WeatheringCopperState(_) => Self::WeatheringCopperState,
            MetaDataValue::Vec3(_) => Self::Vec3,
            MetaDataValue::Quaternion(_) => Self::Quaternion,
            MetaDataValue::ResolvableProfile => Self::ResolvableProfile,
            MetaDataValue::HumanoidArm(_) => Self::HumanoidArm,
            MetaDataValue::DyeColor(_) => Self::DyeColor,
        }
    }

    #[must_use]
    pub const fn value(self) -> EntityDataValue {
        match self {
            Self::Byte => EntityDataValue::Fixed(1),
            Self::Float => EntityDataValue::Fixed(4),
            Self::VarLong => EntityDataValue::VarLong,
            Self::String => EntityDataValue::String,
            Self::Text => EntityDataValue::Text,
            Self::OptionalText => EntityDataValue::OptionalText,
            Self::Slot => EntityDataValue::Id(IdValue::Stack),
            Self::Boolean => EntityDataValue::Bool,
            Self::Rotations | Self::Vec3 => EntityDataValue::Fixed(12),
            Self::BlockPos => EntityDataValue::Fixed(8),
            Self::OptionalBlockPos => EntityDataValue::OptionalFixed(8),
            Self::OptionalLivingEntityReference => EntityDataValue::OptionalFixed(16),
            Self::BlockState => EntityDataValue::Id(IdValue::BlockState),
            Self::OptionalBlockState => EntityDataValue::Id(IdValue::OptionalBlockState),
            Self::Particle => EntityDataValue::Id(IdValue::Particle),
            Self::Particles => EntityDataValue::Particles,
            Self::VillagerData => EntityDataValue::VarInts(3),
            Self::OptionalGlobalPos => EntityDataValue::OptionalGlobalPos,
            Self::Quaternion => EntityDataValue::Fixed(16),
            Self::ResolvableProfile => EntityDataValue::Id(IdValue::Profile),
            Self::Compound => EntityDataValue::Compound,
            Self::InlinePaintingVariant => EntityDataValue::InlinePaintingVariant,
            Self::VarInt
            | Self::Direction
            | Self::OptionalUnsignedInt
            | Self::Pose
            | Self::CatVariant
            | Self::CatSoundVariant
            | Self::CowVariant
            | Self::CowSoundVariant
            | Self::WolfVariant
            | Self::WolfSoundVariant
            | Self::FrogVariant
            | Self::PigVariant
            | Self::PigSoundVariant
            | Self::ChickenVariant
            | Self::ChickenSoundVariant
            | Self::ZombieNautilusVariant
            | Self::PaintingVariant
            | Self::SnifferState
            | Self::ArmadilloState
            | Self::CopperGolemState
            | Self::WeatheringCopperState
            | Self::HumanoidArm
            | Self::DyeColor => EntityDataValue::VarInt,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EntityDataTable {
    kinds: &'static [EntityDataKind],
}

impl EntityDataTable {
    #[must_use]
    pub const fn new(kinds: &'static [EntityDataKind]) -> Self {
        Self { kinds }
    }

    #[must_use]
    pub fn kind(&self, serializer: i32) -> Option<EntityDataKind> {
        usize::try_from(serializer)
            .ok()
            .and_then(|index| self.kinds.get(index))
            .copied()
    }

    #[must_use]
    pub fn value(&self, serializer: i32) -> Option<EntityDataValue> {
        self.kind(serializer).map(EntityDataKind::value)
    }

    #[must_use]
    pub fn id(&self, kind: EntityDataKind) -> Option<i32> {
        self.kinds
            .iter()
            .position(|candidate| *candidate == kind)
            .and_then(|index| i32::try_from(index).ok())
    }

    #[must_use]
    pub fn convert(&self, serializer: i32, to: &Self) -> Option<i32> {
        self.kind(serializer).and_then(|kind| to.id(kind))
    }
}

use EntityDataKind as K;

const KINDS_778: [K; 44] = [
    K::Byte,
    K::VarInt,
    K::VarLong,
    K::Float,
    K::String,
    K::Text,
    K::OptionalText,
    K::Slot,
    K::Boolean,
    K::Rotations,
    K::BlockPos,
    K::OptionalBlockPos,
    K::Direction,
    K::OptionalLivingEntityReference,
    K::BlockState,
    K::OptionalBlockState,
    K::Particle,
    K::Particles,
    K::VillagerData,
    K::OptionalUnsignedInt,
    K::Pose,
    K::CatVariant,
    K::CatSoundVariant,
    K::CowVariant,
    K::CowSoundVariant,
    K::WolfVariant,
    K::WolfSoundVariant,
    K::FrogVariant,
    K::PigVariant,
    K::PigSoundVariant,
    K::ChickenVariant,
    K::ChickenSoundVariant,
    K::ZombieNautilusVariant,
    K::OptionalGlobalPos,
    K::PaintingVariant,
    K::SnifferState,
    K::ArmadilloState,
    K::CopperGolemState,
    K::WeatheringCopperState,
    K::Vec3,
    K::Quaternion,
    K::ResolvableProfile,
    K::HumanoidArm,
    K::DyeColor,
];

const KINDS_775: [K; 43] = [
    K::Byte,
    K::VarInt,
    K::VarLong,
    K::Float,
    K::String,
    K::Text,
    K::OptionalText,
    K::Slot,
    K::Boolean,
    K::Rotations,
    K::BlockPos,
    K::OptionalBlockPos,
    K::Direction,
    K::OptionalLivingEntityReference,
    K::BlockState,
    K::OptionalBlockState,
    K::Particle,
    K::Particles,
    K::VillagerData,
    K::OptionalUnsignedInt,
    K::Pose,
    K::CatVariant,
    K::CatSoundVariant,
    K::CowVariant,
    K::CowSoundVariant,
    K::WolfVariant,
    K::WolfSoundVariant,
    K::FrogVariant,
    K::PigVariant,
    K::PigSoundVariant,
    K::ChickenVariant,
    K::ChickenSoundVariant,
    K::ZombieNautilusVariant,
    K::OptionalGlobalPos,
    K::PaintingVariant,
    K::SnifferState,
    K::ArmadilloState,
    K::CopperGolemState,
    K::WeatheringCopperState,
    K::Vec3,
    K::Quaternion,
    K::ResolvableProfile,
    K::HumanoidArm,
];

const KINDS_774: [K; 39] = [
    K::Byte,
    K::VarInt,
    K::VarLong,
    K::Float,
    K::String,
    K::Text,
    K::OptionalText,
    K::Slot,
    K::Boolean,
    K::Rotations,
    K::BlockPos,
    K::OptionalBlockPos,
    K::Direction,
    K::OptionalLivingEntityReference,
    K::BlockState,
    K::OptionalBlockState,
    K::Particle,
    K::Particles,
    K::VillagerData,
    K::OptionalUnsignedInt,
    K::Pose,
    K::CatVariant,
    K::CowVariant,
    K::WolfVariant,
    K::WolfSoundVariant,
    K::FrogVariant,
    K::PigVariant,
    K::ChickenVariant,
    K::ZombieNautilusVariant,
    K::OptionalGlobalPos,
    K::PaintingVariant,
    K::SnifferState,
    K::ArmadilloState,
    K::CopperGolemState,
    K::WeatheringCopperState,
    K::Vec3,
    K::Quaternion,
    K::ResolvableProfile,
    K::HumanoidArm,
];

const KINDS_773: [K; 37] = [
    K::Byte,
    K::VarInt,
    K::VarLong,
    K::Float,
    K::String,
    K::Text,
    K::OptionalText,
    K::Slot,
    K::Boolean,
    K::Rotations,
    K::BlockPos,
    K::OptionalBlockPos,
    K::Direction,
    K::OptionalLivingEntityReference,
    K::BlockState,
    K::OptionalBlockState,
    K::Particle,
    K::Particles,
    K::VillagerData,
    K::OptionalUnsignedInt,
    K::Pose,
    K::CatVariant,
    K::CowVariant,
    K::WolfVariant,
    K::WolfSoundVariant,
    K::FrogVariant,
    K::PigVariant,
    K::ChickenVariant,
    K::OptionalGlobalPos,
    K::PaintingVariant,
    K::SnifferState,
    K::ArmadilloState,
    K::CopperGolemState,
    K::WeatheringCopperState,
    K::Vec3,
    K::Quaternion,
    K::ResolvableProfile,
];

const KINDS_772: [K; 35] = [
    K::Byte,
    K::VarInt,
    K::VarLong,
    K::Float,
    K::String,
    K::Text,
    K::OptionalText,
    K::Slot,
    K::Boolean,
    K::Rotations,
    K::BlockPos,
    K::OptionalBlockPos,
    K::Direction,
    K::OptionalLivingEntityReference,
    K::BlockState,
    K::OptionalBlockState,
    K::Compound,
    K::Particle,
    K::Particles,
    K::VillagerData,
    K::OptionalUnsignedInt,
    K::Pose,
    K::CatVariant,
    K::CowVariant,
    K::WolfVariant,
    K::WolfSoundVariant,
    K::FrogVariant,
    K::PigVariant,
    K::ChickenVariant,
    K::OptionalGlobalPos,
    K::InlinePaintingVariant,
    K::SnifferState,
    K::ArmadilloState,
    K::Vec3,
    K::Quaternion,
];

pub const ENTITY_DATA_772: EntityDataTable = EntityDataTable::new(&KINDS_772);
pub const ENTITY_DATA_773: EntityDataTable = EntityDataTable::new(&KINDS_773);
pub const ENTITY_DATA_774: EntityDataTable = EntityDataTable::new(&KINDS_774);
pub const ENTITY_DATA_775: EntityDataTable = EntityDataTable::new(&KINDS_775);
pub const ENTITY_DATA_776: EntityDataTable = EntityDataTable::new(&KINDS_775);
pub const ENTITY_DATA_777: EntityDataTable = EntityDataTable::new(&KINDS_778);
pub const ENTITY_DATA_778: EntityDataTable = EntityDataTable::new(&KINDS_778);
