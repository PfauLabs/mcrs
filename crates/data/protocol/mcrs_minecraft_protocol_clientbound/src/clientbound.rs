use crate::advancement::{AdvancementProgress, PositionedAdvancement};
use crate::chat::{ChatTypeId, CompletionAction, FilterMask, PackedSignature};
use crate::chunk::ChunkBlockUpdateEntry;
use crate::game_event::GameEventKind;
use crate::kept_player_data::KeptPlayerData;
use crate::map_item::{MapDecoration, MapRegion};
use crate::mob_effect_flags::MobEffectFlags;
use crate::player_list::{PlayerListActions, PlayerListEntry};
use crate::recipe::{RecipeBookEntry, RecipeBookSettings, RecipePropertySet, SelectableRecipe};
use crate::trade::MerchantOffer;
use glam::DVec3;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_command_tree::CommandNode;
use mcrs_minecraft_core::{Difficulty, Look, LookAnchor, RelativeFlags};
use mcrs_minecraft_entity_attribute::AttributeSnapshot;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds, GameMode};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_menu_key::menu_keys::MenuType;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_particle::ParticleOptions;
use mcrs_minecraft_protocol::common::ClientboundPayload;
use mcrs_minecraft_protocol::{Bounded, Result, VarInt, VarLong};
use mcrs_minecraft_protocol_field::entity::Metadata;
use mcrs_minecraft_protocol_field::player::*;
use mcrs_minecraft_protocol_field::{ByteAngle, CommandSuggestion, Hand, LpVec3};
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_sound::{Sound, SoundCategory};
use mcrs_minecraft_wire::BlockStateNumber;

use mcrs_minecraft_boss_bar::{BossBarFlags, BossBarLook};
use mcrs_minecraft_sound::SoundPosition;
use mcrs_minecraft_team::TeamAction;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::{Decode, Encode};
use mcrs_voxel::BlockPos;
use mcrs_voxel::ColumnPos;
use mcrs_voxel::SectionPos;
use std::borrow::Cow;
use std::io::Write;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundAddEntity {
    pub id: VarInt,
    pub uuid: Uuid,
    pub kind: EntityType,
    pub pos: DVec3,
    pub movement: LpVec3,
    pub pitch: ByteAngle,
    pub yaw: ByteAngle,
    pub head_yaw: ByteAngle,
    pub data: VarInt,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundBlockChangedAck {
    pub sequence: VarInt,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundBlockDestruction {
    pub id: VarInt,
    pub pos: BlockPos,
    pub progress: i8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClientboundBlockEntityData {
    pub pos: BlockPos,
    pub data: Option<(BlockEntityType, NbtCompound)>,
}

impl Decode<'_> for ClientboundBlockEntityData {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let pos = BlockPos::decode(r)?;
        let mut body = std::mem::take(r);
        let data = BlockEntityType::decode(&mut body).ok().and_then(|kind| {
            let data = NbtCompound::decode(&mut body).ok()?;
            body.is_empty().then_some((kind, data))
        });
        Ok(Self { pos, data })
    }
}

impl Encode for ClientboundBlockEntityData {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let (kind, data) = self.data.as_ref().ok_or_else(|| {
            mcrs_minecraft_protocol::Error::invalid("a block entity update without its data")
        })?;
        self.pos.encode(&mut w)?;
        kind.encode(&mut w)?;
        data.encode(&mut w)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundBlockEvent {
    pub pos: BlockPos,
    pub action: u8,
    pub param: u8,
    pub block: VarInt,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundBlockUpdate {
    pub block_pos: BlockPos,
    pub block_state_id: BlockStateNumber,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundChunkBatchFinished {
    pub batch_size: VarInt,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundChunkBatchStart;

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundContainerClose {
    pub container_id: VarInt,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundContainerSetContent {
    pub container_id: VarInt,
    pub state_seqno: VarInt,
    pub slot_data: Vec<WireStack>,
    pub carried_item: WireStack,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundContainerSetData {
    pub container_id: VarInt,
    pub id: i16,
    pub value: i16,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundContainerSetSlot {
    pub container_id: VarInt,
    pub state_seqno: VarInt,
    pub slot: i16,
    pub item: WireStack,
}

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundCustomPayload<'a>(pub ClientboundPayload<'a>);

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundDamageEvent {
    pub entity_id: VarInt,
    pub damage_type: VarInt,
    pub cause_entity_id: VarInt,
    pub direct_entity_id: VarInt,
    pub source_position: Option<DVec3>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundEntityEvent {
    pub entity_id: i32,
    pub entity_status: i8,
}

impl ClientboundEntityEvent {
    pub const DIED: i8 = 3;
    pub const MAIN_HAND_BROKEN: i8 = 47;
    pub const OFF_HAND_BROKEN: i8 = 48;
    pub const HEAD_BROKEN: i8 = 49;
    pub const CHEST_BROKEN: i8 = 50;
    pub const LEGS_BROKEN: i8 = 51;
    pub const FEET_BROKEN: i8 = 52;
    pub const REMOVED: i8 = 60;
    pub const WARDEN_VIBRATION: i8 = 61;
    pub const WARDEN_SONIC_BOOM: i8 = 62;
    pub const BODY_BROKEN: i8 = 65;
    pub const DROWN: i8 = 67;
    pub const SADDLE_BROKEN: i8 = 68;
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct PositionStep {
    pub position: DVec3,
    pub tick_offset: VarInt,
}

#[derive(Clone, Debug, PartialEq, Encode)]
pub enum PositionPath {
    Linear(DVec3),
    Stepped {
        steps: Vec<PositionStep>,
        start_immediately: bool,
    },
}

impl mcrs_minecraft_protocol::Decode<'_> for PositionPath {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        match VarInt::decode(r)?.0 {
            0 => Ok(Self::Linear(mcrs_minecraft_protocol::Decode::decode(r)?)),
            1 => {
                let steps: Vec<PositionStep> = mcrs_minecraft_protocol::Decode::decode(r)?;
                mcrs_minecraft_protocol::wire::ensure!(
                    !steps.is_empty(),
                    "a stepped PositionPath has no step and so no end position"
                );
                Ok(Self::Stepped {
                    steps,
                    start_immediately: bool::decode(r)?,
                })
            }
            tag => Err(mcrs_minecraft_protocol::wire::ErrorKind::UnknownTag {
                ty: "PositionPath",
                tag,
            }
            .into()),
        }
    }
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundEntityPositionSync {
    pub entity_id: VarInt,
    pub position: PositionPath,
    pub look: Look,
    pub head_yaw: f32,
    pub on_ground: bool,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundForgetLevelChunk {
    pub z: i32,
    pub x: i32,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundGameEvent {
    pub game_event: GameEventKind,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundChunksBiomes<'a> {
    pub columns: Vec<crate::chunk::ColumnBiomesData<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundLevelChunkWithLight<'a> {
    pub pos: ColumnPos,
    pub chunk_data: crate::chunk::ChunkData<'a>,
    pub light_data: crate::chunk::LightData<'a>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundLevelEvent {
    pub effect: i32,
    pub pos: BlockPos,
    pub effect_data: i32,
    pub global: bool,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundLevelParticles {
    pub particle: ParticleOptions<Wire>,
    pub override_limiter: bool,
    pub always_show: bool,
    pub pos: DVec3,
    pub dist: [f32; 3],
    pub max_speed: [f32; 3],
    pub count: VarInt,
    pub randomization: ParticleRandomization,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Encode)]
pub enum ParticleRandomization {
    #[default]
    Default,
    Alternative,
    AlternativeWithSpeed,
}

impl mcrs_minecraft_protocol::Decode<'_> for ParticleRandomization {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(match VarInt::decode(r)?.0 {
            1 => Self::Alternative,
            2 => Self::AlternativeWithSpeed,
            _ => Self::Default,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundHurtAnimation {
    pub entity_id: VarInt,
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundAnimate {
    pub entity_id: VarInt,
    pub action: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundSwingAnimation {
    pub entity_id: VarInt,
    pub hand: Hand,
    pub animation: mcrs_minecraft_protocol_field::SwingAnimationKind,
    pub duration: VarInt,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundLightUpdate<'a> {
    pub x: VarInt,
    pub z: VarInt,
    pub light_data: crate::chunk::LightData<'a>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundLogin {
    pub player_id: i32,
    pub hardcore: bool,
    pub dimensions: Vec<
        mcrs_minecraft_resource::ResourceKeyBuf<
            mcrs_minecraft_dimension_key::registry_keys::Dimension,
        >,
    >,
    pub max_players: VarInt,
    pub chunk_radius: VarInt,
    pub simulation_distance: VarInt,
    pub reduced_debug_info: bool,
    pub show_death_screen: bool,
    pub do_limited_crafting: bool,
    pub player_spawn_info: PlayerSpawnInfo,
    pub online_mode: bool,
    pub enforces_secure_chat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct DeltaStep {
    pub ticks: VarInt,
    pub delta: [i16; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VecDelta {
    Linear([i16; 3]),
    Stepped {
        steps: Vec<DeltaStep>,
        start_immediately: bool,
    },
}

impl Default for VecDelta {
    fn default() -> Self {
        Self::Linear([0; 3])
    }
}

impl VecDelta {
    const MIN_ENCODED_STEP_LEN: usize = 7;

    pub fn step_count(&self) -> i32 {
        match self {
            Self::Linear(_) => 0,
            Self::Stepped { steps, .. } => steps.len() as i32,
        }
    }

    fn encode(&self, mut w: impl Write) -> Result<()> {
        match self {
            Self::Linear(delta) => delta.encode(w),
            Self::Stepped {
                steps,
                start_immediately,
            } => {
                start_immediately.encode(&mut w)?;
                for step in steps {
                    step.encode(&mut w)?;
                }
                Ok(())
            }
        }
    }

    fn decode(r: &mut &[u8], step_count: i32) -> Result<Self> {
        if step_count <= 0 {
            return Ok(Self::Linear(mcrs_minecraft_protocol::Decode::decode(r)?));
        }
        let start_immediately = bool::decode(r)?;
        let step_count = step_count as usize;
        mcrs_minecraft_protocol::wire::ensure!(
            step_count <= r.len() / Self::MIN_ENCODED_STEP_LEN,
            "VecDelta with {step_count} steps exceeds the remaining input"
        );
        let mut steps = Vec::with_capacity(step_count);
        for _ in 0..step_count {
            steps.push(DeltaStep::decode(r)?);
        }
        Ok(Self::Stepped {
            steps,
            start_immediately,
        })
    }
}

fn pack_move_properties(on_ground: bool, step_count: i32) -> VarInt {
    VarInt(i32::from(on_ground) | step_count << 1)
}

fn unpack_move_properties(properties: VarInt) -> (bool, i32) {
    (properties.0 & 1 != 0, (properties.0 as u32 >> 1) as i32)
}

#[derive(Clone, Debug)]
pub struct ClientboundMoveEntityPos {
    pub entity_id: VarInt,
    pub delta: VecDelta,
    pub on_ground: bool,
}

impl mcrs_minecraft_protocol::Encode for ClientboundMoveEntityPos {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.entity_id.encode(&mut w)?;
        pack_move_properties(self.on_ground, self.delta.step_count()).encode(&mut w)?;
        self.delta.encode(w)
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for ClientboundMoveEntityPos {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let entity_id = VarInt::decode(r)?;
        let (on_ground, step_count) = unpack_move_properties(VarInt::decode(r)?);
        Ok(Self {
            entity_id,
            delta: VecDelta::decode(r, step_count)?,
            on_ground,
        })
    }
}

#[derive(Clone, Debug)]
pub struct ClientboundMoveEntityPosRot {
    pub entity_id: VarInt,
    pub delta: VecDelta,
    pub y_rot: ByteAngle,
    pub x_rot: ByteAngle,
    pub on_ground: bool,
}

impl mcrs_minecraft_protocol::Encode for ClientboundMoveEntityPosRot {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.entity_id.encode(&mut w)?;
        pack_move_properties(self.on_ground, self.delta.step_count()).encode(&mut w)?;
        self.delta.encode(&mut w)?;
        self.y_rot.encode(&mut w)?;
        self.x_rot.encode(w)
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for ClientboundMoveEntityPosRot {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let entity_id = VarInt::decode(r)?;
        let (on_ground, step_count) = unpack_move_properties(VarInt::decode(r)?);
        let delta = VecDelta::decode(r, step_count)?;
        Ok(Self {
            entity_id,
            delta,
            y_rot: ByteAngle::decode(r)?,
            x_rot: ByteAngle::decode(r)?,
            on_ground,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundMerchantOffers {
    pub container_id: VarInt,
    pub offers: Vec<MerchantOffer>,
    pub villager_level: VarInt,
    pub villager_xp: VarInt,
    pub show_progress: bool,
    pub can_restock: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Encode, Decode)]
pub struct MinecartStep {
    pub position: DVec3,
    pub movement: DVec3,
    pub y_rot: ByteAngle,
    pub x_rot: ByteAngle,
    pub weight: f32,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundMoveMinecartAlongTrack {
    pub entity_id: VarInt,
    pub lerp_steps: Vec<MinecartStep>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundMoveEntityRot {
    pub entity_id: VarInt,
    pub on_ground: bool,
    pub y_rot: ByteAngle,
    pub x_rot: ByteAngle,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundOpenScreen<'a> {
    pub container_id: VarInt,
    pub menu_type: MenuType,
    pub title: RawText<'a>,
}

#[derive(Clone, Debug)]
pub struct ClientboundPlayerInfoUpdate<'a> {
    pub actions: PlayerListActions,
    pub entries: Cow<'a, [PlayerListEntry<'a>]>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundPlayerPosition {
    pub teleport_id: VarInt,
    pub position: DVec3,
    pub velocity: DVec3,
    pub look: Look,
    pub flags: RelativeFlags,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClientboundPlayerAbilities {
    pub invulnerable: bool,
    pub flying: bool,
    pub may_fly: bool,
    pub instant_build: bool,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

impl ClientboundPlayerAbilities {
    #[must_use]
    pub fn new(mode: GameMode, speeds: AbilitySpeeds, was_flying: bool) -> Self {
        let abilities = Abilities::new(mode);
        Self {
            invulnerable: abilities.invulnerable,
            flying: mode.flying_after_change(was_flying),
            may_fly: abilities.may_fly,
            instant_build: abilities.instant_build,
            flying_speed: speeds.flying,
            walking_speed: speeds.walking,
        }
    }
}

impl Encode for ClientboundPlayerAbilities {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let flags = u8::from(self.invulnerable)
            | u8::from(self.flying) << 1
            | u8::from(self.may_fly) << 2
            | u8::from(self.instant_build) << 3;
        flags.encode(&mut w)?;
        self.flying_speed.encode(&mut w)?;
        self.walking_speed.encode(w)
    }
}

impl Decode<'_> for ClientboundPlayerAbilities {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let flags = u8::decode(r)?;
        let [invulnerable, flying, may_fly, instant_build] =
            [0, 1, 2, 3].map(|bit| flags & 1 << bit != 0);
        Ok(Self {
            invulnerable,
            flying,
            may_fly,
            instant_build,
            flying_speed: f32::decode(r)?,
            walking_speed: f32::decode(r)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundPlayerLookAt {
    pub from: LookAnchor,
    pub target: DVec3,
    pub entity: Option<LookAtEntity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct LookAtEntity {
    pub id: VarInt,
    pub anchor: LookAnchor,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundRecipeBookAdd {
    pub entries: Vec<RecipeBookEntry<Wire>>,
    pub replace: bool,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundRecipeBookRemove {
    pub recipes: Vec<VarInt>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundRecipeBookSettings {
    pub book_settings: RecipeBookSettings,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundRemoveEntities {
    pub entity_ids: Vec<VarInt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundRemoveMobEffect {
    pub entity_id: VarInt,
    pub effect: MobEffect,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundRespawn {
    pub player_spawn_info: PlayerSpawnInfo,
    pub data_to_keep: KeptPlayerData,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundRotateHead {
    pub entity_id: VarInt,
    pub y_head_rot: ByteAngle,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundSectionBlocksUpdate<'a> {
    pub chunk_pos: SectionPos,
    pub blocks: Cow<'a, [ChunkBlockUpdateEntry]>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetCursorItem {
    pub contents: WireStack,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundAddEntityMotion {
    pub entity_id: VarInt,
    pub impulse: LpVec3,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetEntityMotion {
    pub entity_id: VarInt,
    pub velocity: LpVec3,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetEntityData<'a> {
    pub entity_id: VarInt,
    pub metadata: Metadata<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClientboundSetEquipment {
    pub entity_id: VarInt,
    pub slots: Vec<(EquipmentSlot, WireStack)>,
}

impl mcrs_minecraft_protocol::Encode for ClientboundSetEquipment {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        mcrs_minecraft_protocol::wire::ensure!(
            !self.slots.is_empty(),
            "SetEquipment with no slots"
        );
        self.entity_id.encode(&mut w)?;
        let last = self.slots.len() - 1;
        for (i, (slot, stack)) in self.slots.iter().enumerate() {
            let continues = if i != last { 0x80 } else { 0 };
            (*slot as u8 | continues).encode(&mut w)?;
            stack.encode(&mut w)?;
        }
        Ok(())
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for ClientboundSetEquipment {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let entity_id = VarInt::decode(r)?;
        let mut slots = Vec::new();
        loop {
            let byte = u8::decode(r)?;
            slots.push((
                EquipmentSlot::from_id(byte & 0x7F).ok_or_else(|| {
                    mcrs_minecraft_protocol::Error::invalid(format!(
                        "invalid equipment slot {}",
                        byte & 0x7F
                    ))
                })?,
                WireStack::decode(r)?,
            ));
            if byte & 0x80 == 0 {
                return Ok(Self { entity_id, slots });
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetExperience {
    pub experience_progress: f32,
    pub experience_level: VarInt,
    pub total_experience: VarInt,
}

#[derive(Clone, Copy, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetHealth {
    pub health: f32,
    pub food: VarInt,
    pub saturation: f32,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetHeldSlot {
    pub slot: VarInt,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetPassengers {
    pub vehicle: VarInt,
    pub passengers: Vec<VarInt>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetPlayerInventory {
    pub slot: VarInt,
    pub contents: WireStack,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundTeleportEntity {
    pub entity_id: VarInt,
    pub position: DVec3,
    pub velocity: DVec3,
    pub look: Look,
    pub relatives: RelativeFlags,
    pub on_ground: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundChangeDifficulty {
    pub difficulty: Difficulty,
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundTickingState {
    pub tick_rate: f32,
    pub frozen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundTickingStep {
    pub steps: VarInt,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundTakeItemEntity {
    pub item_id: VarInt,
    pub player_id: VarInt,
    pub amount: VarInt,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundUpdateAdvancements {
    pub reset: bool,
    pub added: Vec<PositionedAdvancement<Wire>>,
    pub removed: Vec<mcrs_minecraft_resource::ResourceLocationBuf>,
    pub progress: Vec<(
        mcrs_minecraft_resource::ResourceLocationBuf,
        AdvancementProgress,
    )>,
    pub show_advancements: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundUpdateMobEffect {
    pub entity_id: VarInt,
    pub effect: MobEffect,
    pub amplifier: VarInt,
    pub duration: VarInt,
    pub flags: MobEffectFlags,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundUpdateAttributes<'a> {
    pub entity_id: VarInt,
    pub attributes: Vec<AttributeSnapshot<'a>>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundUpdateRecipes {
    pub item_sets: Vec<(
        mcrs_minecraft_resource::ResourceLocationBuf,
        RecipePropertySet<Wire>,
    )>,
    pub stonecutter_recipes: Vec<SelectableRecipe<Wire>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundSetChunkCacheCenter {
    pub x: VarInt,
    pub z: VarInt,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundChunkCacheRadius {
    pub radius: VarInt,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundUpdateTags<'a> {
    pub registries: Vec<mcrs_minecraft_protocol::configuration::RegistryTags<'a>>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundCommands<'a> {
    pub nodes: Vec<CommandNode<'a>>,
    pub root: VarInt,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundCommandSuggestions<'a> {
    pub id: VarInt,
    pub start: VarInt,
    pub length: VarInt,
    pub suggestions: Vec<CommandSuggestion<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundPing {
    pub id: i32,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetTime {
    pub game_time: i64,
    pub clocks: Vec<ClockUpdate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Encode, Decode)]
pub struct ClockUpdate {
    pub clock: VarInt,
    pub total_ticks: VarLong,
    pub partial_tick: f32,
    pub rate: f32,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundTabList<'a> {
    pub header: RawText<'a>,
    pub footer: RawText<'a>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundSystemChatPacket<'a> {
    pub content: RawText<'a>,
    pub overlay: bool,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundSetActionBarText<'a> {
    pub text: RawText<'a>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetTitleText<'a> {
    pub text: RawText<'a>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetSubtitleText<'a> {
    pub text: RawText<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundSetTitlesAnimation {
    pub fade_in: i32,
    pub stay: i32,
    pub fade_out: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode)]
pub struct ClientboundClearTitles {
    pub reset_times: bool,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSetPlayerTeam<'a> {
    pub name: Cow<'a, str>,
    pub action: TeamAction<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClientboundMapItemData<'a> {
    pub map_id: VarInt,
    pub scale: i8,
    pub locked: bool,
    pub decorations: Option<Vec<MapDecoration<'a>>>,
    pub region: Option<MapRegion<'a>>,
}

impl Encode for ClientboundMapItemData<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.map_id.encode(&mut w)?;
        self.scale.encode(&mut w)?;
        self.locked.encode(&mut w)?;
        self.decorations.encode(&mut w)?;
        MapRegion::encode_optional(self.region.as_ref(), w)
    }
}

impl<'a> Decode<'a> for ClientboundMapItemData<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Self {
            map_id: VarInt::decode(r)?,
            scale: i8::decode(r)?,
            locked: bool::decode(r)?,
            decorations: Option::decode(r)?,
            region: MapRegion::decode_optional(r)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub enum BossBarOperation<'a> {
    Add {
        name: RawText<'a>,
        progress: f32,
        look: BossBarLook,
        flags: BossBarFlags,
    },
    Remove,
    UpdateProgress(f32),
    UpdateName(RawText<'a>),
    UpdateStyle(BossBarLook),
    UpdateFlags(BossBarFlags),
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundBossEvent<'a> {
    pub id: Uuid,
    pub operation: BossBarOperation<'a>,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSound {
    pub sound: Sound<Wire>,
    pub category: SoundCategory,
    pub position: SoundPosition,
    pub volume: f32,
    pub pitch: f32,
    pub seed: i64,
}

#[derive(Clone, Debug, PartialEq, Encode, Decode)]
pub struct ClientboundSoundEntity {
    pub sound: Sound<Wire>,
    pub category: SoundCategory,
    pub entity_id: VarInt,
    pub volume: f32,
    pub pitch: f32,
    pub seed: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientboundStopSound {
    pub category: Option<SoundCategory>,
    pub sound: Option<ResourceLocationBuf>,
}

impl ClientboundStopSound {
    const HAS_CATEGORY: u8 = 0x01;
    const HAS_SOUND: u8 = 0x02;
}

impl Encode for ClientboundStopSound {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let category = self.category.map_or(0, |_| Self::HAS_CATEGORY);
        let sound = self.sound.as_ref().map_or(0, |_| Self::HAS_SOUND);
        (category | sound).encode(&mut w)?;
        if let Some(category) = self.category {
            category.encode(&mut w)?;
        }
        if let Some(sound) = &self.sound {
            sound.encode(w)?;
        }
        Ok(())
    }
}

impl Decode<'_> for ClientboundStopSound {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let flags = u8::decode(r)?;
        let category = (flags & Self::HAS_CATEGORY != 0)
            .then(|| SoundCategory::decode(r))
            .transpose()?;
        let sound = (flags & Self::HAS_SOUND != 0)
            .then(|| ResourceLocationBuf::decode(r))
            .transpose()?;
        Ok(Self { category, sound })
    }
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundDisguisedChat<'a> {
    pub message: RawText<'a>,
    pub chat_type: ChatTypeId,
    pub sender_name: RawText<'a>,
    pub target_name: Option<RawText<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundPlayerCombatKill<'a> {
    pub player_id: VarInt,
    pub message: RawText<'a>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundPlayerChat<'a> {
    pub global_index: VarInt,
    pub body: PlayerChatBody<'a>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct PlayerChatBody<'a> {
    pub sender: Uuid,
    pub index: VarInt,
    pub signature: Option<&'a [u8; 256]>,
    pub content: Bounded<&'a str, 256>,
    pub timestamp: u64,
    pub salt: u64,
    pub last_seen: Bounded<Vec<PackedSignature<'a>>, 20>,
    pub unsigned_content: Option<RawText<'a>>,
    pub filter: FilterMask,
    pub chat_type: ChatTypeId,
    pub sender_name: RawText<'a>,
    pub target_name: Option<RawText<'a>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundCustomChatCompletions<'a> {
    pub action: CompletionAction,
    pub entries: Vec<Cow<'a, str>>,
}

#[derive(Clone, Debug, Encode, Decode)]
pub struct ClientboundPlayerInfoRemove {
    pub players: Vec<Uuid>,
}

impl mcrs_minecraft_protocol::Encode for ClientboundPlayerInfoUpdate<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.actions.into_bits().encode(&mut w)?;

        VarInt(self.entries.len() as i32).encode(&mut w)?;

        for entry in self.entries.as_ref() {
            entry.player_uuid.encode(&mut w)?;

            if self.actions.add_player() {
                entry.username.encode(&mut w)?;
                entry.properties.encode(&mut w)?;
            }

            if self.actions.initialize_chat() {
                entry.chat_session.encode(&mut w)?;
            }

            if self.actions.update_game_mode() {
                entry.game_mode.encode(&mut w)?;
            }

            if self.actions.update_listed() {
                entry.listed.encode(&mut w)?;
            }

            if self.actions.update_latency() {
                VarInt(entry.ping).encode(&mut w)?;
            }

            if self.actions.update_display_name() {
                entry.display_name.encode(&mut w)?;
            }

            if self.actions.update_list_order() {
                VarInt(entry.list_order).encode(&mut w)?;
            }

            if self.actions.update_hat() {
                entry.show_hat.encode(&mut w)?;
            }
        }

        Ok(())
    }
}

impl<'a> mcrs_minecraft_protocol::Decode<'a> for ClientboundPlayerInfoUpdate<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let actions = PlayerListActions::from_bits(u8::decode(r)?);

        let mut entries = vec![];

        for _ in 0..VarInt::decode(r)?.0 {
            let mut entry = PlayerListEntry {
                player_uuid: Uuid::decode(r)?,
                ..Default::default()
            };

            if actions.add_player() {
                entry.username = mcrs_minecraft_protocol::Decode::decode(r)?;
                entry.properties = mcrs_minecraft_protocol::Decode::decode(r)?;
            }

            if actions.initialize_chat() {
                entry.chat_session = mcrs_minecraft_protocol::Decode::decode(r)?;
            }

            if actions.update_game_mode() {
                entry.game_mode = mcrs_minecraft_protocol::Decode::decode(r)?;
            }

            if actions.update_listed() {
                entry.listed = mcrs_minecraft_protocol::Decode::decode(r)?;
            }

            if actions.update_latency() {
                entry.ping = VarInt::decode(r)?.0;
            }

            if actions.update_display_name() {
                entry.display_name = mcrs_minecraft_protocol::Decode::decode(r)?;
            }

            if actions.update_list_order() {
                entry.list_order = VarInt::decode(r)?.0;
            }

            if actions.update_hat() {
                entry.show_hat = mcrs_minecraft_protocol::Decode::decode(r)?;
            }

            entries.push(entry);
        }

        Ok(Self {
            actions,
            entries: entries.into(),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_event_test() {
        let mut bytes = Vec::new();
        ClientboundLevelEvent {
            effect: 2001,
            pos: BlockPos::new(2, -60, 0),
            effect_data: 1,
            global: false,
        }
        .encode(&mut bytes)
        .unwrap();

        assert_eq!(
            bytes,
            [
                0x00, 0x00, 0x07, 0xD1, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x0F, 0xC4, 0x00, 0x00,
                0x00, 0x01, 0x00
            ]
        );
    }

    #[test]
    fn section_blocks_update_packs_each_block_into_a_var_long() {
        let entry = |y, block_state| {
            ChunkBlockUpdateEntry::new()
                .with_off_x(10)
                .with_off_y(y)
                .with_off_z(8)
                .with_block_state(block_state)
        };
        let mut bytes = Vec::new();
        ClientboundSectionBlocksUpdate {
            chunk_pos: SectionPos::new(12, -4, 12),
            blocks: vec![entry(6, 89), entry(7, 0)].into(),
        }
        .encode(&mut bytes)
        .unwrap();

        assert_eq!(
            bytes,
            [
                0x00, 0x00, 0x30, 0x00, 0x00, 0xCF, 0xFF, 0xFC, 0x02, 0x86, 0xB5, 0x16, 0x87, 0x15
            ]
        );
    }
}
