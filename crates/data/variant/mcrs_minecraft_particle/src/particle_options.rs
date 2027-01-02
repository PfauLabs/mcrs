use mcrs_minecraft_resource::ResourceKeyBuf;
use std::collections::BTreeMap;

use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_codec::{
    ArgbInt, Int, NonNegativeFloat, PositiveInt, RgbInt, is_default, is_one, one, text_entries,
};
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_item::ItemValue;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_registries::{Refs, Resolved, Wire, registry_value};
use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use mcrs_minecraft_wire::BlockStateNumber;
use mcrs_minecraft_wire::{Decode, Encode, ErrorKind, Sink, VarInt};
use mcrs_minecraft_wire::{FromWire, WireNames};
use mcrs_voxel::BlockPos;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

macro_rules! particle_types {
    ($($variant:ident $(($payload:ty))?),* $(,)?) => {
        #[registry_value]
        #[data_value(registry = mcrs_minecraft_particle_key::particle_type_keys::ParticleType)]
        #[derive(mcrs_minecraft_registries::FromWire)]
        #[derive(Clone, Debug, PartialEq)]
        pub enum ParticleOptions<M: Refs = Resolved> {
            $($variant $(($payload))?),*
        }
    };
}

#[macro_export]
macro_rules! for_each_particle_type {
    ($callback:ident) => {
        $callback! {
        AngryVillager,
        Block(BlockParticle<M>),
        BlockMarker(BlockParticle<M>),
        Bubble,
        SulfurBubbles,
        NoxiousGas,
        NoxiousGasCloud,
        Geyser(GeyserParticle),
        GeyserBase(GeyserBaseParticle),
        GeyserPoof(GeyserBaseParticle),
        GeyserPlume(GeyserParticle),
        Cloud,
        CopperFireFlame,
        Crit,
        DamageIndicator,
        DragonBreath(PowerParticle),
        DrippingLava,
        FallingLava,
        LandingLava,
        DrippingWater,
        FallingWater,
        Dust(DustParticle),
        DustColorTransition(DustColorTransitionParticle),
        Effect(SpellParticle),
        ElderGuardian,
        EnchantedHit,
        Enchant,
        EndRod,
        EntityEffect(ColorParticle),
        ExplosionEmitter,
        Explosion,
        Freezing,
        Gust,
        SmallGust,
        GustEmitterLarge,
        GustEmitterSmall,
        SonicBoom,
        FallingDust(BlockParticle<M>),
        Firework,
        Fishing,
        Flame,
        Infested,
        CherryLeaves,
        PaleOakLeaves,
        RedPoplarLeaves,
        OrangePoplarLeaves,
        YellowPoplarLeaves,
        TintedLeaves(ColorParticle),
        SculkSoul,
        SculkCharge(SculkChargeParticle),
        SculkChargePop,
        SoulFireFlame,
        Soul,
        Flash(ColorParticle),
        HappyVillager,
        Composter,
        Heart,
        InstantEffect(SpellParticle),
        Item(ItemParticle<M>),
        Vibration(VibrationParticle),
        Trail(TrailParticle),
        PauseMobGrowth,
        ResetMobGrowth,
        ItemSlime,
        ItemCobweb,
        LargeSmoke,
        Lava,
        Mycelium,
        Note,
        Poof,
        Portal,
        Rain,
        Smoke,
        WhiteSmoke,
        Sneeze,
        Spit,
        SquidInk,
        SweepAttack,
        TotemOfUndying,
        Underwater,
        Splash,
        Witch,
        BubblePop,
        CurrentDown(CurrentDownParticle),
        BubbleColumnUp(BubbleColumnUpParticle),
        Nautilus,
        Dolphin,
        CampfireCosySmoke,
        CampfireSignalSmoke,
        DrippingHoney,
        FallingHoney,
        LandingHoney,
        FallingNectar,
        FallingSporeBlossom,
        Ash,
        CrimsonSpore,
        WarpedSpore,
        SporeBlossomAir,
        DrippingObsidianTear,
        FallingObsidianTear,
        LandingObsidianTear,
        ReversePortal,
        WhiteAsh,
        SmallFlame,
        Snowflake,
        DrippingDripstoneLava,
        FallingDripstoneLava,
        DrippingDripstoneWater,
        FallingDripstoneWater,
        GlowSquidInk,
        Glow,
        WaxOn,
        WaxOff,
        ElectricSpark,
        Scrape,
        Shriek(ShriekParticle),
        EggCrack,
        DustPlume,
        TrialSpawnerDetection,
        TrialSpawnerDetectionOminous,
        VaultConnection,
        DustPillar(BlockParticle<M>),
        OminousSpawning,
        RaidOmen,
        TrialOmen,
        BlockCrumble(BlockParticle<M>),
        Firefly,
        SulfurCubeGoo,
        }
    };
}

for_each_particle_type!(particle_types);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockStateValue {
    pub block: ResourceKeyBuf<Block>,
    pub properties: BTreeMap<String, String>,
}

#[data_value]
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum BlockStateRepr {
    Id(ResourceKeyBuf<Block>),
    State {
        id: ResourceKeyBuf<Block>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "text_entries"
        )]
        properties: Option<BTreeMap<String, String>>,
    },
}

impl Serialize for BlockStateValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.properties.is_empty() {
            return BlockStateRepr::Id(self.block.clone()).serialize(s);
        }
        BlockStateRepr::State {
            id: self.block.clone(),
            properties: Some(self.properties.clone()),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for BlockStateValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match BlockStateRepr::deserialize(d)? {
            BlockStateRepr::Id(block) => BlockStateValue {
                block,
                properties: BTreeMap::new(),
            },
            BlockStateRepr::State { id, properties } => BlockStateValue {
                block: id,
                properties: properties.unwrap_or_default(),
            },
        })
    }
}

impl Resolve for BlockStateValue {
    type Named = Self;

    fn resolve<C: Resolver>(named: Self, _: &C) -> Result<Self, ResolveError> {
        Ok(named)
    }

    fn name<C: Namer + Resolver>(&self, _: &C) -> Result<Self, ResolveError> {
        Ok(self.clone())
    }
}

impl FromWire for BlockStateValue {
    type Wire = BlockStateNumber;

    fn from_wire<C: WireNames>(wire: BlockStateNumber, ctx: &C) -> Result<Self, ResolveError> {
        let (block, properties) = ctx.block_state(wire.0)?;
        Ok(BlockStateValue {
            block: ResourceKeyBuf::from_location(block),
            properties: properties.into_iter().collect(),
        })
    }

    fn to_wire<C: WireNames>(&self, ctx: &C) -> Result<BlockStateNumber, ResolveError> {
        let properties: Vec<(&str, &str)> = self
            .properties
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        ctx.block_state_id(self.block.location(), &properties)
            .map(BlockStateNumber)
    }
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
pub struct BlockParticle<M: Refs = Resolved> {
    pub block_state: M::Value<BlockStateValue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeyserParticle {
    pub water_blocks: PositiveInt,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeyserBaseParticle {
    pub water_blocks: PositiveInt,
    pub burst_impulse_base: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct PowerParticle {
    #[serde(default = "one")]
    pub power: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ParticleScale(pub f32);

impl ParticleScale {
    pub const MIN: f32 = 0.01;
    pub const MAX: f32 = 4.0;

    pub fn clamped(scale: f32) -> Self {
        ParticleScale(scale.clamp(Self::MIN, Self::MAX))
    }
}

impl<'de> Deserialize<'de> for ParticleScale {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let scale = f32::deserialize(d)?;
        if !(Self::MIN..=Self::MAX).contains(&scale) {
            return Err(D::Error::custom(format_args!(
                "Value must be within range [{:?};{:?}]: {scale:?}",
                Self::MIN,
                Self::MAX
            )));
        }
        Ok(ParticleScale(scale))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct DustParticle {
    pub color: RgbInt,
    pub scale: ParticleScale,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct DustColorTransitionParticle {
    pub from_color: RgbInt,
    pub to_color: RgbInt,
    pub scale: ParticleScale,
}

fn white() -> RgbInt {
    RgbInt(-1)
}

fn is_white(color: &RgbInt) -> bool {
    *color == white()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct SpellParticle {
    #[serde(default = "white", skip_serializing_if = "is_white")]
    pub color: RgbInt,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub power: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct ColorParticle {
    pub color: ArgbInt,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct SculkChargeParticle {
    pub roll: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurrentDownParticle {
    pub radius: NonNegativeFloat,
}

fn probability<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let chance = f32::deserialize(d)?;
    if !(chance.is_sign_positive() && chance <= 1.0) {
        return Err(D::Error::custom(format_args!(
            "Value must be within range [0.0;1.0]: {chance:?}"
        )));
    }
    Ok(chance)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct BubbleColumnUpParticle {
    #[serde(
        default,
        deserialize_with = "probability",
        skip_serializing_if = "is_default"
    )]
    pub pop_chance: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShriekParticle {
    pub delay: Int,
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire,
    Clone,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    Encode,
    Decode,
)]
pub struct ItemParticle<M: Refs = Resolved> {
    pub item: ItemValue<M>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PositionSource {
    Block { pos: BlockPos },
    Entity { entity_id: i32, y_offset: f32 },
}

#[data_value(registry = mcrs_minecraft_particle_key::position_source_type_keys::PositionSourceType, key_last)]
enum PositionSourceRepr {
    Block {
        #[serde(deserialize_with = "mcrs_minecraft_codec::strict")]
        pos: [i32; 3],
    },
    Entity {},
}

impl Serialize for PositionSource {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let Self::Block { pos } = self else {
            return Err(serde::ser::Error::custom(
                "Entity position sources are not allowed",
            ));
        };
        PositionSourceRepr::Block {
            pos: [pos.x, pos.y, pos.z],
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for PositionSource {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match <PositionSourceRepr as Deserialize>::deserialize(d)? {
            PositionSourceRepr::Block { pos: [x, y, z] } => Ok(Self::Block {
                pos: BlockPos::new(x, y, z),
            }),
            PositionSourceRepr::Entity {} => {
                Err(D::Error::custom("Entity position sources are not allowed"))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VibrationParticle {
    pub destination: PositionSource,
    pub arrival_in_ticks: Int,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrailParticle {
    pub target: [f64; 3],
    pub color: RgbInt,
    pub duration: PositiveInt,
}

macro_rules! particle_wire {
    ($($variant:ident $(($payload:ty))?),* $(,)?) => {
        fn encode_payload(options: &ParticleOptions<Wire>, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
            match options {
                $(variant_pattern!(ParticleOptions::$variant, payload $(: $payload)?) => {
                    encode_arm!(payload, out $(, $payload)?)
                })*
            }
        }

        fn decode_payload(kind: ParticleType, r: &mut &[u8]) -> mcrs_minecraft_wire::Result<ParticleOptions<Wire>> {
            Ok(match kind {
                $(ParticleType::$variant => decode_arm!(ParticleOptions::$variant, r $(, $payload)?)),*
            })
        }
    };
}

macro_rules! variant_pattern {
    ($variant:path, $binding:ident) => {
        $variant
    };
    ($variant:path, $binding:ident : $payload:ty) => {
        $variant($binding)
    };
}

macro_rules! encode_arm {
    ($binding:ident, $w:ident) => {
        Ok(())
    };
    ($binding:ident, $w:ident, $payload:ty) => {
        $binding.encode($w)
    };
}

macro_rules! decode_arm {
    ($variant:path, $r:ident) => {
        $variant
    };
    ($variant:path, $r:ident, $payload:ty) => {
        $variant(Decode::decode($r)?)
    };
}

crate::for_each_particle_type!(particle_wire);

impl Encode for ParticleOptions<Wire> {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.kind().encode(out)?;
        encode_payload(self, out)
    }
}

impl Decode<'_> for ParticleOptions<Wire> {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        let kind = ParticleType::decode(r)?;
        decode_payload(kind, r)
    }
}

impl Encode for GeyserParticle {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.water_blocks.0.encode(out)
    }
}

impl Decode<'_> for GeyserParticle {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(GeyserParticle {
            water_blocks: mcrs_minecraft_codec::Bounded(i32::decode(r)?),
        })
    }
}

impl Encode for GeyserBaseParticle {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.water_blocks.0.encode(out)?;
        self.burst_impulse_base.encode(out)
    }
}

impl Decode<'_> for GeyserBaseParticle {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(GeyserBaseParticle {
            water_blocks: mcrs_minecraft_codec::Bounded(i32::decode(r)?),
            burst_impulse_base: f32::decode(r)?,
        })
    }
}

impl Encode for CurrentDownParticle {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.radius.0.encode(out)
    }
}

impl Decode<'_> for CurrentDownParticle {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(CurrentDownParticle {
            radius: NonNegativeFloat(f32::decode(r)?),
        })
    }
}

impl Encode for ParticleScale {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.0.encode(out)
    }
}

impl Decode<'_> for ParticleScale {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(Self::clamped(f32::decode(r)?))
    }
}

impl Encode for ShriekParticle {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        VarInt(self.delay.0).encode(out)
    }
}

impl Decode<'_> for ShriekParticle {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(ShriekParticle {
            delay: VarInt::decode(r)?.0.into(),
        })
    }
}

impl Encode for PositionSource {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        match self {
            PositionSource::Block { pos } => {
                VarInt(0).encode(out)?;
                pos.encode(out)
            }
            PositionSource::Entity {
                entity_id,
                y_offset,
            } => {
                VarInt(1).encode(out)?;
                VarInt(*entity_id).encode(out)?;
                y_offset.encode(out)
            }
        }
    }
}

impl Decode<'_> for PositionSource {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(match VarInt::decode(r)?.0 {
            0 => PositionSource::Block {
                pos: Decode::decode(r)?,
            },
            1 => PositionSource::Entity {
                entity_id: VarInt::decode(r)?.0,
                y_offset: f32::decode(r)?,
            },
            tag => {
                let ty = "PositionSource";
                return Err(ErrorKind::UnknownTag { ty, tag }.into());
            }
        })
    }
}

impl Encode for VibrationParticle {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.destination.encode(out)?;
        VarInt(self.arrival_in_ticks.0).encode(out)
    }
}

impl Decode<'_> for VibrationParticle {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(VibrationParticle {
            destination: PositionSource::decode(r)?,
            arrival_in_ticks: VarInt::decode(r)?.0.into(),
        })
    }
}

impl Encode for TrailParticle {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        self.target.encode(out)?;
        self.color.encode(out)?;
        VarInt(self.duration.0).encode(out)
    }
}

impl Decode<'_> for TrailParticle {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Ok(TrailParticle {
            target: <[f64; 3]>::decode(r)?,
            color: RgbInt::decode(r)?,
            duration: mcrs_minecraft_codec::Bounded(VarInt::decode(r)?.0),
        })
    }
}
