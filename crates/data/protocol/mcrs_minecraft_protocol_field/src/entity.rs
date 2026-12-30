use crate::GlobalPos;
use crate::WireLookup;
use glam::{Vec3, Vec4};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_entity::villager::VillagerData;
use mcrs_minecraft_entity_data_key::registry_keys::{
    CatSoundVariant, CatVariant, ChickenSoundVariant, ChickenVariant, CowSoundVariant, CowVariant,
    FrogVariant, PigSoundVariant, PigVariant, WolfSoundVariant, WolfVariant, ZombieNautilusVariant,
};
use mcrs_minecraft_item::DyeColor;
use mcrs_minecraft_item_component_key::registry_keys::PaintingVariantValue;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_particle::ParticleOptions;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_profile::Profile;
use mcrs_minecraft_protocol::{Result, VarInt, VarLong};
use mcrs_minecraft_registries::{FromWire, Ref, ResolveError, Resolved, Wire, WireId};
use mcrs_minecraft_resource::Registered;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::BlockStateNumber;
use mcrs_minecraft_wire::{BlockStates, Decode, Encode};
use mcrs_minecraft_wire::{decode_registry_id, encode_registry_id};
use mcrs_voxel::BlockPos;
use std::io::Write;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct MetadataEntry<'a> {
    pub index: u8,
    pub value: MetaDataValue<'a>,
}

impl mcrs_minecraft_protocol::Encode for MetadataEntry<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        mcrs_minecraft_protocol::wire::ensure!(
            self.index != METADATA_END,
            "entity data index {METADATA_END} is the end marker"
        );
        self.index.encode(&mut w)?;
        self.value.encode(w)
    }
}

impl<'a> mcrs_minecraft_protocol::Decode<'a> for MetadataEntry<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Self {
            index: u8::decode(r)?,
            value: MetaDataValue::decode(r)?,
        })
    }
}

pub const METADATA_END: u8 = 0xFF;

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct MobLooks {
    pub type_entries: Vec<MetadataEntry<'static>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Metadata<'a>(pub Vec<MetadataEntry<'a>>);

impl mcrs_minecraft_protocol::Encode for Metadata<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        for entry in &self.0 {
            entry.encode(&mut w)?;
        }
        METADATA_END.encode(w)
    }
}

impl<'a> mcrs_minecraft_protocol::Decode<'a> for Metadata<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let mut entries = Vec::new();
        loop {
            let index = u8::decode(r)?;
            if index == METADATA_END {
                return Ok(Self(entries));
            }
            entries.push(MetadataEntry {
                index,
                value: MetaDataValue::decode(r)?,
            });
        }
    }
}

impl Metadata<'_> {
    pub fn check<L: NameIds + IdNames>(
        self,
        lookup: &WireLookup<'_>,
        names: &L,
    ) -> Result<(), ResolveError> {
        fn named<R: Registered>(lookup: &WireLookup<'_>, id: Id<R>) -> Result<(), ResolveError> {
            Id::<R>::from_wire(WireId::new(id.number()), lookup).map(drop)
        }
        fn state(lookup: &WireLookup<'_>, state: BlockStateNumber) -> Result<(), ResolveError> {
            lookup.block_state(state.0).map(drop)
        }
        fn particle(
            lookup: &WireLookup<'_>,
            particle: ParticleOptions<Wire>,
        ) -> Result<(), ResolveError> {
            ParticleOptions::from_wire(particle, lookup).map(drop)
        }
        self.0.into_iter().try_for_each(|entry| match entry.value {
            MetaDataValue::Slot(stack) => stack
                .read(names)
                .map(drop)
                .map_err(|error| ResolveError::new(error.to_string())),
            MetaDataValue::CatVariant(id) => named(lookup, id),
            MetaDataValue::CatSoundVariant(id) => named(lookup, id),
            MetaDataValue::CowVariant(id) => named(lookup, id),
            MetaDataValue::CowSoundVariant(id) => named(lookup, id),
            MetaDataValue::WolfVariant(id) => named(lookup, id),
            MetaDataValue::WolfSoundVariant(id) => named(lookup, id),
            MetaDataValue::FrogVariant(id) => named(lookup, id),
            MetaDataValue::PigVariant(id) => named(lookup, id),
            MetaDataValue::PigSoundVariant(id) => named(lookup, id),
            MetaDataValue::ChickenVariant(id) => named(lookup, id),
            MetaDataValue::ChickenSoundVariant(id) => named(lookup, id),
            MetaDataValue::ZombieNautilusVariant(id) => named(lookup, id),
            MetaDataValue::PaintingVariant(variant) => Ref::<
                Resolved,
                PaintingVariantValue,
                mcrs_minecraft_item::PaintingVariantValue,
            >::from_wire(variant, lookup)
            .map(drop),
            MetaDataValue::BlockState(id) => state(lookup, id),
            MetaDataValue::Particle(options) => particle(lookup, options),
            MetaDataValue::Particles(all) => all
                .into_iter()
                .try_for_each(|options| particle(lookup, options)),
            MetaDataValue::Byte(_)
            | MetaDataValue::VarInt(_)
            | MetaDataValue::VarLong(_)
            | MetaDataValue::Float(_)
            | MetaDataValue::String(_)
            | MetaDataValue::Text(_)
            | MetaDataValue::OptionalText(_)
            | MetaDataValue::Boolean(_)
            | MetaDataValue::Rotations(_)
            | MetaDataValue::BlockPos(_)
            | MetaDataValue::OptionalBlockState(_)
            | MetaDataValue::OptionalBlockPos(_)
            | MetaDataValue::Direction(_)
            | MetaDataValue::OptionalLivingEntityReference(_)
            | MetaDataValue::VillagerData(_)
            | MetaDataValue::OptionalUnsignedInt(_)
            | MetaDataValue::Pose(_)
            | MetaDataValue::OptionalGlobalPos(_)
            | MetaDataValue::SnifferState(_)
            | MetaDataValue::ArmadilloState(_)
            | MetaDataValue::CopperGolemState(_)
            | MetaDataValue::WeatheringCopperState(_)
            | MetaDataValue::Vec3(_)
            | MetaDataValue::Quaternion(_)
            | MetaDataValue::ResolvableProfile(_)
            | MetaDataValue::HumanoidArm(_)
            | MetaDataValue::DyeColor(_) => Ok(()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Encode, Decode)]
pub enum MetaDataValue<'a> {
    Byte(i8),
    VarInt(VarInt),
    VarLong(VarLong),
    Float(f32),
    String(&'a str),
    Text(RawText<'a>),
    OptionalText(Option<RawText<'a>>),
    Slot(WireStack),
    Boolean(bool),
    Rotations(Vec3),
    BlockPos(BlockPos),
    OptionalBlockPos(Option<BlockPos>),
    Direction(Direction),
    OptionalLivingEntityReference(Option<Uuid>),
    BlockState(BlockStateNumber),
    OptionalBlockState(OptionalBlockState),
    Particle(ParticleOptions<Wire>),
    Particles(Vec<ParticleOptions<Wire>>),
    VillagerData(VillagerData),
    OptionalUnsignedInt(OptionalUnsignedInt),
    Pose(Pose),
    CatVariant(Id<CatVariant>),
    CatSoundVariant(Id<CatSoundVariant>),
    CowVariant(Id<CowVariant>),
    CowSoundVariant(Id<CowSoundVariant>),
    WolfVariant(Id<WolfVariant>),
    WolfSoundVariant(Id<WolfSoundVariant>),
    FrogVariant(Id<FrogVariant>),
    PigVariant(Id<PigVariant>),
    PigSoundVariant(Id<PigSoundVariant>),
    ChickenVariant(Id<ChickenVariant>),
    ChickenSoundVariant(Id<ChickenSoundVariant>),
    ZombieNautilusVariant(Id<ZombieNautilusVariant>),
    OptionalGlobalPos(Option<GlobalPos>),
    PaintingVariant(
        Ref<Wire, PaintingVariantValue, mcrs_minecraft_item::PaintingVariantValue<Wire>>,
    ),
    SnifferState(SnifferState),
    ArmadilloState(ArmadilloState),
    CopperGolemState(CopperGolemState),
    WeatheringCopperState(WeatheringCopperState),
    Vec3(Vec3),
    Quaternion(Vec4),
    ResolvableProfile(Profile),
    HumanoidArm(MainArm),
    DyeColor(DyeColor),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OptionalBlockState(pub Option<BlockStateNumber>);

impl mcrs_minecraft_protocol::Encode for OptionalBlockState {
    fn encode(&self, w: impl Write) -> Result<()> {
        encode_registry_id(self.0.map_or(0, |state| state.0), w)
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for OptionalBlockState {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let id = decode_registry_id(r)?;
        Ok(Self((id != 0).then_some(BlockStateNumber(id))))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OptionalUnsignedInt(pub Option<u32>);

impl mcrs_minecraft_protocol::Encode for OptionalUnsignedInt {
    fn encode(&self, w: impl Write) -> Result<()> {
        VarInt(self.0.map_or(0, |value| value as i32 + 1)).encode(w)
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for OptionalUnsignedInt {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let raw = VarInt::decode(r)?.0;
        Ok(Self((raw != 0).then(|| raw as u32 - 1)))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Encode, Decode)]
pub enum WeatheringCopperState {
    Unaffected,
    Exposed,
    Weathered,
    Oxidized,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum SnifferState {
    Idling,
    FeelingHappy,
    Scenting,
    Sniffing,
    Searching,
    Digging,
    Rising,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum ArmadilloState {
    Idle,
    Rolling,
    Scared,
    Unrolling,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum CopperGolemState {
    Idle,
    GettingItem,
    GettingNoItem,
    DroppingItem,
    DroppingNoItem,
}
