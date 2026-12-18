use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_client_connection::{ClientConnection, ConnectionEnded};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_game_mode::{Abilities, GameMode, PlayerGameMode};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::PiercingWeapon;
use mcrs_minecraft_item_shape::{Elements, EntrySet, Holds, Leaf, Typed, ValueRef, ValueView};
use mcrs_minecraft_item_stack::{Kind, PatchEntry};
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::{VarInt, WritePacket};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockDestruction, ClientboundPlayerPosition,
};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAttack, ServerboundPlayerAction, ServerboundPunch, ServerboundSpectatorAction,
    ServerboundUseItemOn,
};
use mcrs_minecraft_registries::{CurrentRegistries, Tags};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_volume::{BlockVolume, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::attack_counter_plugin::{self, AttackCounterPlugin};
use mcrs_minecraft_client_column::AIR;
use mcrs_minecraft_client_column_cache::{BlockPredictions, ColumnStore};
use mcrs_minecraft_client_player::{LocalMotion, LocalPlayerTick, PermissionLevel, eye_height};
use mcrs_minecraft_client_session::{ClientGameTime, JoinedGame, Player, session_boundary};
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_client_world::attack_input::{AttackInput, UseInput};
use mcrs_minecraft_client_world::block_target::{BlockHit, Reach, Target};
use mcrs_minecraft_client_world::frame_target::{Pickable, Targets, pick};
use mcrs_minecraft_client_world::hotbar_sync::SendSelectedSlot;
use mcrs_minecraft_client_world::scripted_input::ScriptedInput;

const BREAK_DELAY: u8 = 5;
const USE_ITEM_DELAY: u8 = 4;
const OFF_HAND_SLOT: usize = 40;
const MISS_COOLDOWN: u32 = 10;
const SCREEN_MISS_COOLDOWN: u32 = 10_000;
const CRACK_MAX_DISTANCE_SQ: f64 = 32.0 * 32.0;
const CRACK_EXPIRE_TICKS: u64 = 400;
const CRACK_EXPIRE_INTERVAL: u64 = 20;
const MAX_CRACK_STAGE: u8 = 9;

const OPERATOR_BLOCKS: [Block; 7] = [
    Block::CommandBlock,
    Block::ChainCommandBlock,
    Block::RepeatingCommandBlock,
    Block::StructureBlock,
    Block::Jigsaw,
    Block::TestBlock,
    Block::TestInstanceBlock,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActiveCrack {
    pub pos: BlockPos,
    pub stage: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CrackEntry {
    pos: BlockPos,
    stage: u8,
    updated_tick: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LocalCrack {
    entity_id: i32,
    pos: BlockPos,
    stage: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ResolvedCrack {
    pos: BlockPos,
    stage: u8,
    entity_id: i32,
}

#[derive(Resource, Default, Clone, Debug)]
pub struct BlockCracks {
    camera: DVec3,
    local: Option<LocalCrack>,
    remote: HashMap<i32, CrackEntry>,
    visible: Vec<ResolvedCrack>,
    last_tick: u64,
    revision: u64,
}

impl BlockCracks {
    pub fn iter(&self) -> impl Iterator<Item = ActiveCrack> + '_ {
        self.visible.iter().map(|entry| ActiveCrack {
            pos: entry.pos,
            stage: entry.stage,
        })
    }

    pub fn set_camera(&mut self, pos: DVec3) {
        if self.camera == pos {
            return;
        }
        self.camera = pos;
        if self.local.is_none() && self.remote.is_empty() {
            return;
        }
        self.rebuild_visible();
    }

    pub fn set_local(&mut self, entity_id: i32, pos: BlockPos, stage: u8) {
        let next = Some(LocalCrack {
            entity_id,
            pos,
            stage: stage.min(MAX_CRACK_STAGE),
        });
        if self.local != next {
            self.local = next;
            self.rebuild_visible();
        }
    }

    pub fn clear_local(&mut self) {
        if self.local.take().is_some() {
            self.rebuild_visible();
        }
    }

    pub fn record_remote(&mut self, entity_id: i32, pos: BlockPos, progress: i8, world_tick: u64) {
        match u8::try_from(progress)
            .ok()
            .filter(|&stage| stage <= MAX_CRACK_STAGE)
        {
            Some(stage) => {
                self.remote.insert(
                    entity_id,
                    CrackEntry {
                        pos,
                        stage,
                        updated_tick: world_tick,
                    },
                );
                self.rebuild_visible();
            }
            None => {
                if self.remote.remove(&entity_id).is_some() {
                    self.rebuild_visible();
                }
            }
        }
    }

    pub fn expire_stale(&mut self, world_tick: u64) {
        self.last_tick = world_tick;
        if !world_tick.is_multiple_of(CRACK_EXPIRE_INTERVAL) || self.remote.is_empty() {
            return;
        }
        let before = self.remote.len();
        self.remote
            .retain(|_, entry| world_tick.saturating_sub(entry.updated_tick) <= CRACK_EXPIRE_TICKS);
        if self.remote.len() != before {
            self.rebuild_visible();
        }
    }

    pub fn clear(&mut self) {
        if self.local.is_some() || !self.remote.is_empty() || !self.visible.is_empty() {
            self.local = None;
            self.remote.clear();
            self.visible.clear();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    #[must_use]
    pub fn stage_at(&self, pos: BlockPos) -> Option<u8> {
        self.visible
            .iter()
            .find(|entry| entry.pos == pos)
            .map(|entry| entry.stage)
    }

    #[must_use]
    pub fn breaker_at(&self, pos: BlockPos) -> Option<(u8, i32)> {
        self.visible
            .iter()
            .find(|entry| entry.pos == pos)
            .map(|entry| (entry.stage, entry.entity_id))
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn rebuild_visible(&mut self) {
        self.visible.clear();
        for (&entity_id, entry) in &self.remote {
            insert_visible(
                &mut self.visible,
                self.camera,
                entity_id,
                entry.pos,
                entry.stage,
            );
        }
        if let Some(local) = self.local {
            insert_visible(
                &mut self.visible,
                self.camera,
                local.entity_id,
                local.pos,
                local.stage,
            );
        }
        self.visible
            .sort_unstable_by_key(|entry| (entry.pos.x, entry.pos.y, entry.pos.z));
        self.revision = self.revision.wrapping_add(1);
    }
}

fn insert_visible(
    visible: &mut Vec<ResolvedCrack>,
    camera: DVec3,
    entity_id: i32,
    pos: BlockPos,
    stage: u8,
) {
    let center = pos.as_ivec3().as_dvec3() + DVec3::splat(0.5);
    if camera.distance_squared(center) > CRACK_MAX_DISTANCE_SQ {
        return;
    }
    if let Some(existing) = visible.iter_mut().find(|entry| entry.pos == pos) {
        if (stage, entity_id) > (existing.stage, existing.entity_id) {
            existing.stage = stage;
            existing.entity_id = entity_id;
        }
        return;
    }
    visible.push(ResolvedCrack {
        pos,
        stage,
        entity_id,
    });
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwingTrigger {
    pub hand: Hand,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalBlockBroken {
    pub pos: BlockPos,
    pub state: BlockStateId,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MiningEffects {
    pub haste: Option<u8>,
    pub conduit_power: Option<u8>,
    pub mining_fatigue: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreakSpeedInputs {
    pub hardness: f32,
    pub item_speed: f32,
    pub can_harvest: bool,
    pub mining_efficiency: f32,
    pub block_break_speed: f32,
    pub submerged_mining_speed: f32,
    pub eyes_in_water: bool,
    pub on_ground: bool,
    pub effects: MiningEffects,
}

impl Default for BreakSpeedInputs {
    fn default() -> Self {
        Self {
            hardness: 1.0,
            item_speed: 1.0,
            can_harvest: true,
            mining_efficiency: 0.0,
            block_break_speed: 1.0,
            submerged_mining_speed: 0.2,
            eyes_in_water: false,
            on_ground: true,
            effects: MiningEffects::default(),
        }
    }
}

#[must_use]
pub fn break_progress_per_tick(inputs: &BreakSpeedInputs) -> f32 {
    if inputs.hardness < 0.0 {
        return 0.0;
    }
    if inputs.hardness == 0.0 {
        return 1.0;
    }
    let mut speed = inputs.item_speed;
    if speed > 1.0 {
        speed += inputs.mining_efficiency;
    }
    let haste_amplifier = match (inputs.effects.haste, inputs.effects.conduit_power) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    };
    if let Some(amplifier) = haste_amplifier {
        speed *= 1.0 + (f32::from(amplifier) + 1.0) * 0.2;
    }
    if let Some(amplifier) = inputs.effects.mining_fatigue {
        speed *= 0.3_f32.powi(i32::from(amplifier) + 1);
    }
    speed *= inputs.block_break_speed;
    if inputs.eyes_in_water {
        speed *= inputs.submerged_mining_speed;
    }
    if !inputs.on_ground {
        speed /= 5.0;
    }
    let harvest_divisor = if inputs.can_harvest { 30.0 } else { 100.0 };
    speed / inputs.hardness / harvest_divisor
}

fn crack_stage(progress: f32) -> Option<u8> {
    if progress <= 0.0 {
        return None;
    }
    let scaled = (progress * 10.0)
        .floor()
        .clamp(0.0, f32::from(MAX_CRACK_STAGE));
    Some(scaled as u8)
}

pub struct BlockBreakingPlugin;

impl Plugin for BlockBreakingPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AttackCounterPlugin>() {
            app.add_plugins(AttackCounterPlugin);
        }
        app.init_resource::<AttackInput>()
            .init_resource::<UseInput>()
            .init_resource::<UseItemDelay>()
            .init_resource::<Attack>()
            .init_resource::<BlockCracks>()
            .init_resource::<ScriptedInput>()
            .add_message::<ConnectionEnded>()
            .add_message::<SwingTrigger>()
            .add_message::<LocalBlockBroken>()
            .add_observer(on_block_destruction)
            .add_observer(on_player_position)
            .add_systems(Update, clear_on_session_boundary.run_if(session_boundary))
            .add_systems(
                FixedUpdate,
                (
                    expire_cracks,
                    attack.after(SendSelectedSlot).before(LocalPlayerTick),
                    use_item_on.after(attack).before(LocalPlayerTick),
                ),
            );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outgoing {
    Start {
        pos: BlockPos,
        face: Direction,
        sequence: i32,
    },
    ChangeFace {
        pos: BlockPos,
        face: Direction,
    },
    Abort {
        pos: BlockPos,
        face: Direction,
    },
    Stop {
        pos: BlockPos,
        face: Direction,
        sequence: i32,
    },
    Attack(Entity),
    Spectate(Option<Entity>),
    Punch,
    Stab,
}

pub trait BreakWorld {
    fn is_air(&self, pos: BlockPos) -> bool;

    fn predict_break(&mut self, pos: BlockPos) -> i32;

    fn next_sequence(&mut self) -> i32 {
        0
    }

    fn break_progress(&self, _pos: BlockPos) -> f32 {
        0.0
    }

    fn held_slot(&self) -> u8 {
        0
    }

    fn held_item_key(&self) -> u64 {
        0
    }

    fn is_creative_flag(&self, mode: GameMode) -> bool {
        mode == GameMode::Creative
    }

    fn can_break_in_adventure(&self, _pos: BlockPos) -> bool {
        false
    }

    fn set_local_crack(&mut self, _pos: BlockPos, _stage: u8) {}

    fn clear_local_crack(&mut self) {}

    fn send(&mut self, packet: Outgoing);

    fn holds_piercing_weapon(&self) -> bool {
        false
    }

    fn uses_item(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ActiveBreak {
    pos: BlockPos,
    face: Direction,
    slot: u8,
    item_key: u64,
    progress: f32,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Attack {
    break_delay: u8,
    miss_cooldown: u32,
    active: Option<ActiveBreak>,
}

impl Attack {
    pub fn abort<W: BreakWorld>(&mut self, world: &mut W) {
        if let Some(active) = self.active.take() {
            world.send(Outgoing::Abort {
                pos: active.pos,
                face: Direction::Down,
            });
            world.clear_local_crack();
        }
    }

    pub fn clear(&mut self) {
        self.break_delay = 0;
        self.miss_cooldown = 0;
        self.active = None;
    }

    #[must_use]
    pub fn progress(&self) -> f32 {
        self.active.map_or(0.0, |active| active.progress)
    }

    #[must_use]
    pub fn active_pos(&self) -> Option<BlockPos> {
        self.active.map(|active| active.pos)
    }

    #[must_use]
    pub fn active_hit(&self) -> Option<(BlockPos, Direction)> {
        self.active.map(|active| (active.pos, active.face))
    }

    fn take_active_pos(&mut self) -> Option<BlockPos> {
        self.active.take().map(|active| active.pos)
    }

    pub fn tick<W: BreakWorld>(
        &mut self,
        input: AttackInput,
        target: Option<Target>,
        mode: GameMode,
        world: &mut W,
    ) {
        if input.screen_open {
            self.miss_cooldown = SCREEN_MISS_COOLDOWN;
            self.abort(world);
            return;
        }
        let mut broke_at_once = false;
        for _ in 0..input.presses {
            broke_at_once |= self.press(target, mode, world);
        }
        if input.down && !broke_at_once {
            if self.miss_cooldown == 0 {
                self.hold(target, mode, world);
            } else {
                self.abort(world);
            }
        } else {
            self.miss_cooldown = 0;
            if !input.down {
                self.abort(world);
            }
        }
        self.miss_cooldown = self.miss_cooldown.saturating_sub(1);
    }

    fn press<W: BreakWorld>(
        &mut self,
        target: Option<Target>,
        mode: GameMode,
        world: &mut W,
    ) -> bool {
        if self.miss_cooldown > 0 || world.uses_item() {
            self.abort(world);
            return false;
        }
        if mode == GameMode::Spectator {
            self.abort(world);
            world.send(Outgoing::Spectate(match target {
                Some(Target::Entity(hit)) => Some(hit.entity),
                _ => None,
            }));
            return false;
        }
        if world.holds_piercing_weapon() {
            self.abort(world);
            world.send(Outgoing::Stab);
            return false;
        }
        let creative = world.is_creative_flag(mode);
        let mut broke_at_once = false;
        match target {
            Some(Target::Entity(hit)) => {
                self.abort(world);
                world.send(Outgoing::Attack(hit.entity));
                if creative {
                    self.break_delay = BREAK_DELAY;
                }
            }
            Some(Target::Block(hit)) if !world.is_air(hit.pos) => {
                if creative {
                    self.abort(world);
                    self.start_creative(hit, world);
                } else if mode != GameMode::Adventure || world.can_break_in_adventure(hit.pos) {
                    self.start_survival(hit, world);
                } else {
                    self.abort(world);
                }
                broke_at_once = world.is_air(hit.pos);
            }
            _ => {
                self.abort(world);
                if !creative {
                    self.miss_cooldown = MISS_COOLDOWN;
                }
            }
        }
        world.send(Outgoing::Punch);
        broke_at_once
    }

    fn hold<W: BreakWorld>(&mut self, target: Option<Target>, mode: GameMode, world: &mut W) {
        if world.uses_item() || world.holds_piercing_weapon() || mode == GameMode::Spectator {
            self.abort(world);
            return;
        }
        let Some(Target::Block(hit)) = target else {
            self.abort(world);
            return;
        };
        if world.is_air(hit.pos) {
            self.abort(world);
            return;
        }
        if world.is_creative_flag(mode) {
            self.abort(world);
            if self.break_delay > 0 {
                self.break_delay -= 1;
            } else {
                self.start_creative(hit, world);
            }
            world.send(Outgoing::Punch);
            return;
        }
        if mode == GameMode::Adventure && !world.can_break_in_adventure(hit.pos) {
            self.abort(world);
            return;
        }
        self.continue_survival(hit, world);
    }

    fn start_creative<W: BreakWorld>(&mut self, hit: BlockHit, world: &mut W) {
        let sequence = world.predict_break(hit.pos);
        world.send(Outgoing::Start {
            pos: hit.pos,
            face: hit.face,
            sequence,
        });
        self.break_delay = BREAK_DELAY;
    }

    fn start_survival<W: BreakWorld>(&mut self, hit: BlockHit, world: &mut W) {
        let slot = world.held_slot();
        let item_key = world.held_item_key();
        if let Some(old) = self.active.take()
            && (old.pos != hit.pos || old.slot != slot || old.item_key != item_key)
        {
            world.send(Outgoing::Abort {
                pos: old.pos,
                face: hit.face,
            });
            world.clear_local_crack();
        }
        let rate = world.break_progress(hit.pos);
        if rate >= 1.0 {
            let sequence = world.predict_break(hit.pos);
            world.send(Outgoing::Start {
                pos: hit.pos,
                face: hit.face,
                sequence,
            });
            self.active = None;
            world.clear_local_crack();
            return;
        }
        let sequence = world.next_sequence();
        self.active = Some(ActiveBreak {
            pos: hit.pos,
            face: hit.face,
            slot,
            item_key,
            progress: 0.0,
        });
        world.clear_local_crack();
        world.send(Outgoing::Start {
            pos: hit.pos,
            face: hit.face,
            sequence,
        });
    }

    fn continue_survival<W: BreakWorld>(&mut self, hit: BlockHit, world: &mut W) {
        if self.break_delay > 0 {
            self.break_delay -= 1;
            world.send(Outgoing::Punch);
            return;
        }
        let slot = world.held_slot();
        let item_key = world.held_item_key();
        let matches_active = self.active.is_some_and(|active| {
            active.pos == hit.pos && active.slot == slot && active.item_key == item_key
        });
        if !matches_active {
            self.start_survival(hit, world);
            world.send(Outgoing::Punch);
            return;
        }
        let Some(active) = self.active.as_mut() else {
            return;
        };
        active.progress += world.break_progress(hit.pos);
        if active.progress >= 1.0 {
            let pos = active.pos;
            let face = hit.face;
            let sequence = world.predict_break(pos);
            world.send(Outgoing::Stop {
                pos,
                face,
                sequence,
            });
            self.active = None;
            self.break_delay = BREAK_DELAY;
            world.clear_local_crack();
            world.send(Outgoing::Punch);
            return;
        }
        if hit.face != active.face {
            active.face = hit.face;
            world.send(Outgoing::ChangeFace {
                pos: active.pos,
                face: hit.face,
            });
        }
        match crack_stage(active.progress) {
            Some(stage) => world.set_local_crack(active.pos, stage),
            None => world.clear_local_crack(),
        }
        world.send(Outgoing::Punch);
    }
}

struct ToolComponent<'a> {
    rules: Option<Elements<'a>>,
    default_mining_speed: f32,
    can_destroy_blocks_in_creative: bool,
}

impl<'a> Typed<'a> for ToolComponent<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::Tool.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        let Ok(ValueView::Record(record)) = ValueView::of(value) else {
            return None;
        };
        let rules = match record.field(0).ok().and_then(|v| ValueView::of(v).ok()) {
            Some(ValueView::Elements(elements)) => Some(elements),
            _ => None,
        };
        let default_mining_speed = match record.field(1).ok().and_then(|v| ValueView::of(v).ok()) {
            Some(ValueView::Leaf(Leaf::Float(speed))) => speed,
            _ => 1.0,
        };
        let can_destroy_blocks_in_creative =
            match record.field(3).ok().and_then(|v| ValueView::of(v).ok()) {
                Some(ValueView::Leaf(Leaf::Bool(allow))) => allow,
                _ => true,
            };
        Some(Self {
            rules,
            default_mining_speed,
            can_destroy_blocks_in_creative,
        })
    }
}

impl ToolComponent<'_> {
    fn evaluate(&self, block: Id<Block>, tags: Option<&Tags<Block>>) -> (f32, bool) {
        let mut speed = None;
        let mut correct_for_drops = None;
        if let Some(rules) = self.rules {
            for rule in rules.map_while(Result::ok) {
                let Ok(ValueView::Record(record)) = ValueView::of(rule) else {
                    continue;
                };
                let Ok(ValueView::EntrySet(set)) = record.field(0).and_then(ValueView::of) else {
                    continue;
                };
                if !block_in_set(block, set, tags) {
                    continue;
                }
                if speed.is_none()
                    && let Ok(ValueView::Optional(Some(raw))) =
                        record.field(1).and_then(ValueView::of)
                    && let Ok(ValueView::Leaf(Leaf::Float(value))) = ValueView::of(raw)
                {
                    speed = Some(value);
                }
                if correct_for_drops.is_none()
                    && let Ok(ValueView::Optional(Some(raw))) =
                        record.field(2).and_then(ValueView::of)
                    && let Ok(ValueView::Leaf(Leaf::Bool(value))) = ValueView::of(raw)
                {
                    correct_for_drops = Some(value);
                }
            }
        }
        (
            speed.unwrap_or(self.default_mining_speed),
            correct_for_drops.unwrap_or(false),
        )
    }
}

fn block_in_set(block: Id<Block>, set: EntrySet<'_>, tags: Option<&Tags<Block>>) -> bool {
    match set {
        EntrySet::Ids(mut ids) => ids.any(|id| id == Ok(i32::from(block.number()))),
        EntrySet::Tag(number) => tags.is_some_and(|tags| {
            tags.iter()
                .find(|(tag, _)| i32::try_from(tag.index()) == Ok(number))
                .is_some_and(|(tag, _)| tags.contains(tag, block))
        }),
    }
}

fn item_fingerprint(kind: Kind, patch: &[PatchEntry]) -> u64 {
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    patch.hash(&mut hasher);
    hasher.finish()
}

fn eyes_in_water(blocks: &BlockDefinitions, store: &ColumnStore, eye: DVec3) -> bool {
    store.block(BlockPos::from(eye)).is_ok_and(|state| {
        blocks
            .state(state)
            .fluid
            .is_some_and(|fluid| fluid.fluid == Fluid::Water.id())
    })
}

fn broken_state(blocks: &BlockDefinitions, old: BlockStateId) -> BlockStateId {
    match blocks.state(old).fluid {
        Some(fluid) if fluid.fluid == Fluid::Water.id() => {
            blocks.default_state_of(Block::Water.id())
        }
        _ => AIR,
    }
}

fn knock_back_attacker(attacker: &mut PlayerState, attack_knockback: f32) {
    let sprint = if attacker.sprint0 { 0.5 } else { 0.0 };
    if attack_knockback / 2.0 + sprint > 0.0 {
        attacker.body.velocity *= DVec3::new(0.6, 1.0, 0.6);
        attacker.sprint0 = false;
    }
}

fn is_operator_block(blocks: &BlockDefinitions, state: BlockStateId) -> bool {
    blocks.block_index(state).is_some_and(|block| {
        OPERATOR_BLOCKS
            .iter()
            .any(|operator| operator.id() == block)
    })
}

fn current_world_tick(
    game_time: Option<&ClientGameTime>,
    gui_tick: Option<&GuiTick>,
    fallback: u64,
) -> u64 {
    if let Some(ticks) = game_time.and_then(|time| time.0)
        && let Ok(ticks) = u64::try_from(ticks)
    {
        return ticks;
    }
    if let Some(tick) = gui_tick {
        return tick.0;
    }
    fallback
}

struct MinerContext<'a> {
    mining_efficiency: f32,
    block_break_speed: f32,
    submerged_mining_speed: f32,
    eyes_in_water: bool,
    on_ground: bool,
    effects: MiningEffects,
    creative_override: Option<bool>,
    slot: u8,
    item_key: u64,
    tool: Option<ToolComponent<'a>>,
    block_tags: Option<Tags<Block>>,
    local_entity_id: i32,
}

struct ClientWorld<'a, 'w, 's, 'm, 'b> {
    targets: &'a Query<'w, 's, Targets, Pickable>,
    attacker: Option<Mut<'a, LocalMotion>>,
    attack_knockback: f32,
    counter: Option<Mut<'a, AttackCounter>>,
    tick: Option<&'a GuiTick>,
    store: &'a mut ColumnStore,
    predictions: &'a mut BlockPredictions,
    blocks: &'a BlockDefinitions,
    connection: &'a mut ClientConnection,
    cracks: &'a mut BlockCracks,
    swings: &'a mut MessageWriter<'m, SwingTrigger>,
    broken: &'a mut MessageWriter<'b, LocalBlockBroken>,
    permission: PermissionLevel,
    piercing: bool,
    using_item: bool,
    miner: MinerContext<'a>,
}

impl BreakWorld for ClientWorld<'_, '_, '_, '_, '_> {
    fn is_air(&self, pos: BlockPos) -> bool {
        match self.store.block(pos) {
            Ok(state) => state == AIR,
            Err(Unavailable::Outside | Unavailable::Unloaded | Unavailable::Foreign) => true,
        }
    }

    fn next_sequence(&mut self) -> i32 {
        self.predictions.next_sequence()
    }

    fn predict_break(&mut self, pos: BlockPos) -> i32 {
        let sequence = self.predictions.next_sequence();
        let Ok(old) = self.store.block(pos) else {
            return sequence;
        };
        let tool_refused = self.miner.creative_override.unwrap_or(false)
            && self
                .miner
                .tool
                .as_ref()
                .is_some_and(|tool| !tool.can_destroy_blocks_in_creative);
        let refused = tool_refused
            || (is_operator_block(self.blocks, old)
                && self.permission < PermissionLevel::GAMEMASTERS);
        if old == AIR || refused {
            return sequence;
        }
        if let Some(replaced) = self.store.set_block(pos, broken_state(self.blocks, old)) {
            self.predictions.record(sequence, pos, replaced);
            self.broken.write(LocalBlockBroken { pos, state: old });
        }
        sequence
    }

    fn break_progress(&self, pos: BlockPos) -> f32 {
        let Ok(state) = self.store.block(pos) else {
            return 0.0;
        };
        if state == AIR {
            return 0.0;
        }
        let data = self.blocks.state(state);
        let (item_speed, tool_harvests) =
            match (self.miner.tool.as_ref(), self.blocks.block_index(state)) {
                (Some(tool), Some(block)) => tool.evaluate(block, self.miner.block_tags.as_ref()),
                _ => (1.0, false),
            };
        let can_harvest = !data
            .flags
            .contains(BlockStateFlags::REQUIRES_CORRECT_TOOL_FOR_DROPS)
            || tool_harvests;
        break_progress_per_tick(&BreakSpeedInputs {
            hardness: data.hardness,
            item_speed,
            can_harvest,
            mining_efficiency: self.miner.mining_efficiency,
            block_break_speed: self.miner.block_break_speed,
            submerged_mining_speed: self.miner.submerged_mining_speed,
            eyes_in_water: self.miner.eyes_in_water,
            on_ground: self.miner.on_ground,
            effects: self.miner.effects,
        })
    }

    fn held_slot(&self) -> u8 {
        self.miner.slot
    }

    fn held_item_key(&self) -> u64 {
        self.miner.item_key
    }

    fn is_creative_flag(&self, mode: GameMode) -> bool {
        self.miner
            .creative_override
            .unwrap_or(mode == GameMode::Creative)
    }

    fn set_local_crack(&mut self, pos: BlockPos, stage: u8) {
        self.cracks
            .set_local(self.miner.local_entity_id, pos, stage);
    }

    fn clear_local_crack(&mut self) {
        self.cracks.clear_local();
    }

    fn holds_piercing_weapon(&self) -> bool {
        self.piercing
    }

    fn uses_item(&self) -> bool {
        self.using_item
    }

    fn send(&mut self, packet: Outgoing) {
        match packet {
            Outgoing::Start {
                pos,
                face,
                sequence,
            } => self.connection.write_packet(&ServerboundPlayerAction {
                action: PlayerAction::StartDestroyBlock,
                pos,
                direction: face,
                sequence: VarInt(sequence),
            }),
            Outgoing::ChangeFace { pos, face } => {
                self.connection.write_packet(&ServerboundPlayerAction {
                    action: PlayerAction::ChangeDestroyDirection,
                    pos,
                    direction: face,
                    sequence: VarInt(0),
                });
            }
            Outgoing::Abort { pos, face } => {
                self.connection.write_packet(&ServerboundPlayerAction {
                    action: PlayerAction::AbortDestroyBlock,
                    pos,
                    direction: face,
                    sequence: VarInt(0),
                });
            }
            Outgoing::Stop {
                pos,
                face,
                sequence,
            } => self.connection.write_packet(&ServerboundPlayerAction {
                action: PlayerAction::StopDestroyBlock,
                pos,
                direction: face,
                sequence: VarInt(sequence),
            }),
            Outgoing::Stab => self.connection.write_packet(&ServerboundPlayerAction {
                action: PlayerAction::Stab,
                pos: BlockPos::new(0, 0, 0),
                direction: Direction::Down,
                sequence: VarInt(0),
            }),
            Outgoing::Attack(entity) => {
                let Ok((_, target, ..)) = self.targets.get(entity) else {
                    return;
                };
                self.connection.write_packet(&ServerboundAttack {
                    entity_id: VarInt(target.network_id),
                });
                self.reset_counter();
                if target.kind == EntityType::Player
                    && let Some(attacker) = self.attacker.as_mut()
                {
                    knock_back_attacker(&mut attacker.0, self.attack_knockback);
                }
            }
            Outgoing::Spectate(entity) => {
                let target = match entity {
                    None => 0,
                    Some(entity) => match self.targets.get(entity) {
                        Ok((_, target, ..)) => target.network_id.saturating_add(1),
                        Err(_) => return,
                    },
                };
                self.connection.write_packet(&ServerboundSpectatorAction {
                    target: VarInt(target),
                });
            }
            Outgoing::Punch => {
                self.connection.write_packet(&ServerboundPunch);
                self.swings.write(SwingTrigger { hand: Hand::Main });
                self.reset_counter();
            }
        }
    }
}

impl ClientWorld<'_, '_, '_, '_, '_> {
    fn reset_counter(&mut self) {
        if let Some(counter) = self.counter.as_mut() {
            attack_counter_plugin::reset(counter.reborrow(), self.tick);
        }
    }
}

fn on_block_destruction(
    event: On<Received<ClientboundBlockDestruction>>,
    mut cracks: ResMut<BlockCracks>,
    game_time: Option<Res<ClientGameTime>>,
    gui_tick: Option<Res<GuiTick>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let tick = current_world_tick(game_time.as_deref(), gui_tick.as_deref(), cracks.last_tick);
    cracks.record_remote(packet.id.0, packet.pos, packet.progress, tick);
}

fn on_player_position(
    event: On<Received<ClientboundPlayerPosition>>,
    mut attack: ResMut<Attack>,
    mut cracks: ResMut<BlockCracks>,
    mut connections: Query<(&mut ClientConnection, &ConnectionState)>,
) {
    if event.packet().is_none() {
        return;
    }
    let Some(pos) = attack.take_active_pos() else {
        return;
    };
    cracks.clear_local();
    if let Ok((mut connection, state)) = connections.get_mut(event.entity)
        && *state == ConnectionState::Game
    {
        connection.write_packet(&ServerboundPlayerAction {
            action: PlayerAction::AbortDestroyBlock,
            pos,
            direction: Direction::Down,
            sequence: VarInt(0),
        });
    }
}

#[derive(Resource, Default, Clone, Copy, Debug)]
struct UseItemDelay(u8);

fn clear_on_session_boundary(
    mut attack: ResMut<Attack>,
    mut cracks: ResMut<BlockCracks>,
    mut use_delay: ResMut<UseItemDelay>,
) {
    attack.clear();
    cracks.clear();
    use_delay.0 = 0;
}

fn expire_cracks(
    mut cracks: ResMut<BlockCracks>,
    game_time: Option<Res<ClientGameTime>>,
    gui_tick: Option<Res<GuiTick>>,
    mut local_tick: Local<u64>,
) {
    *local_tick = local_tick.saturating_add(1);
    let tick = current_world_tick(game_time.as_deref(), gui_tick.as_deref(), *local_tick);
    cracks.expire_stale(tick);
}

type LocalPlayerQuery = (
    &'static PhysicsTransform,
    Option<&'static mut LocalMotion>,
    Option<&'static AttributeInstances>,
    Option<&'static PlayerGameMode>,
    Option<&'static Abilities>,
    Option<&'static PermissionLevel>,
    Option<&'static mut AttackCounter>,
    Option<&'static Slots>,
    Option<&'static Selected>,
    Option<&'static SyncedData>,
    Option<&'static MiningEffects>,
);

fn attribute_f32(instances: Option<&AttributeInstances>, attr: Attribute, default: f32) -> f32 {
    instances
        .and_then(|instances| instances.value(attr))
        .map_or(default, |value| value as f32)
}

fn attack(
    mut input: ResMut<AttackInput>,
    mut attack: ResMut<Attack>,
    mut cracks: ResMut<BlockCracks>,
    mut swings: MessageWriter<SwingTrigger>,
    mut broken: MessageWriter<LocalBlockBroken>,
    scripted: Res<ScriptedInput>,
    player: Single<LocalPlayerQuery, With<Player>>,
    stacks: Option<Stacks>,
    registries: Option<Res<CurrentRegistries>>,
    tick: Option<Res<GuiTick>>,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState, Option<&JoinedGame>)>>,
    blocks: Option<Res<Blocks>>,
    store: Option<ResMut<ColumnStore>>,
    predictions: Option<ResMut<BlockPredictions>>,
    targets: Query<Targets, Pickable>,
) {
    let input = input.take().with(scripted.attack);
    let (
        transform,
        motion,
        instances,
        mode,
        abilities,
        permission,
        counter,
        slots,
        selected,
        synced,
        effects,
    ) = player.into_inner();
    let eye = transform.translation + DVec3::Y * f64::from(eye_height(motion.as_deref()));
    cracks.set_camera(eye);
    let (
        Some(reach),
        Some(connection),
        Some(mode),
        Some(blocks),
        Some(mut store),
        Some(mut predictions),
    ) = (
        instances.and_then(Reach::from_instances),
        connection,
        mode,
        blocks,
        store,
        predictions,
    )
    else {
        return;
    };
    let (mut connection, state, joined) = connection.into_inner();
    if *state != ConnectionState::Game {
        attack.clear();
        cracks.clear();
        return;
    }
    let target = pick(
        transform,
        motion.as_deref(),
        reach,
        &blocks,
        &store,
        &targets,
    );
    let held_view = slots
        .zip(selected)
        .and_then(|(slots, selected)| slots.get(usize::from(selected.0)))
        .and_then(|stack| stacks.as_ref()?.view(stack));
    let item_key = held_view.map_or(0, |view| item_fingerprint(view.kind(), view.patch()));
    let piercing = held_view.is_some_and(|view| {
        let piercing: Option<PiercingWeapon> = view.get();
        piercing.is_some()
    });
    let tool: Option<ToolComponent<'_>> = held_view.as_ref().and_then(Holds::get);
    let miner = MinerContext {
        mining_efficiency: attribute_f32(instances, Attribute::MiningEfficiency, 0.0),
        block_break_speed: attribute_f32(instances, Attribute::BlockBreakSpeed, 1.0),
        submerged_mining_speed: attribute_f32(instances, Attribute::SubmergedMiningSpeed, 0.2),
        eyes_in_water: eyes_in_water(&blocks, &store, eye),
        on_ground: motion
            .as_deref()
            .is_none_or(|motion| motion.0.body.flags.on_ground),
        effects: effects.copied().unwrap_or_default(),
        creative_override: abilities.map(|abilities| abilities.instant_build),
        slot: selected.map_or(0, |selected| selected.0),
        item_key,
        tool,
        block_tags: registries
            .as_deref()
            .and_then(|registries| registries.tags::<Block>()),
        local_entity_id: joined.map_or(i32::MIN, |joined| joined.player_id),
    };
    let mut world = ClientWorld {
        targets: &targets,
        attacker: motion,
        attack_knockback: attribute_f32(instances, Attribute::AttackKnockback, 0.0),
        counter,
        tick: tick.as_deref(),
        store: &mut store,
        predictions: &mut predictions,
        blocks: &blocks,
        connection: &mut connection,
        cracks: &mut cracks,
        swings: &mut swings,
        broken: &mut broken,
        permission: permission.copied().unwrap_or_default(),
        piercing,
        using_item: synced.is_some_and(SyncedData::is_using_item),
        miner,
    };
    attack.tick(input, target, mode.0, &mut world);
}

#[expect(
    clippy::too_many_arguments,
    reason = "mirrors attack system inputs to reuse exact reach and block pick state"
)]
fn use_item_on(
    mut input: ResMut<UseInput>,
    mut delay: ResMut<UseItemDelay>,
    attack: Res<Attack>,
    mut swings: MessageWriter<SwingTrigger>,
    player: Single<
        (
            &PhysicsTransform,
            Option<&LocalMotion>,
            Option<&AttributeInstances>,
            Option<&PlayerGameMode>,
            Option<&Slots>,
            Option<&Selected>,
            Option<&SyncedData>,
        ),
        With<Player>,
    >,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
    blocks: Option<Res<Blocks>>,
    store: Option<Res<ColumnStore>>,
    predictions: Option<ResMut<BlockPredictions>>,
    targets: Query<Targets, Pickable>,
) {
    let input = input.take();
    delay.0 = delay.0.saturating_sub(1);
    if input.screen_open || (!input.down && input.presses == 0) {
        delay.0 = 0;
        return;
    }
    let uses = if input.presses > 0 {
        input.presses
    } else if delay.0 == 0 {
        1
    } else {
        return;
    };
    let (transform, motion, instances, mode, slots, selected, synced) = player.into_inner();
    if attack.active_pos().is_some()
        || synced.is_some_and(SyncedData::is_using_item)
        || mode.is_none_or(|mode| mode.0 == GameMode::Spectator)
    {
        return;
    }
    let (Some(reach), Some(connection), Some(blocks), Some(store), Some(mut predictions)) = (
        instances.and_then(Reach::from_instances),
        connection,
        blocks,
        store,
        predictions,
    ) else {
        return;
    };
    let (mut connection, state) = connection.into_inner();
    if *state != ConnectionState::Game {
        delay.0 = 0;
        return;
    }
    let Some(Target::Block(hit)) = pick(transform, motion, reach, &blocks, &store, &targets) else {
        return;
    };
    if store.block(hit.pos).is_ok_and(|state| state == AIR) {
        return;
    }
    let has_main = slots
        .zip(selected)
        .and_then(|(slots, selected)| slots.get(usize::from(selected.0)))
        .is_some();
    let has_off = slots.and_then(|slots| slots.get(OFF_HAND_SLOT)).is_some();
    let (hand, swings_hand) = if has_main {
        (Hand::Main, true)
    } else if has_off {
        (Hand::Off, true)
    } else {
        (Hand::Main, false)
    };
    let cursor = (hit.point - hit.pos.as_ivec3().as_dvec3())
        .as_vec3()
        .clamp(Vec3::ZERO, Vec3::ONE);
    for _ in 0..uses {
        let sequence = predictions.next_sequence();
        connection.write_packet(&ServerboundUseItemOn {
            hand,
            block_pos: hit.pos,
            face: hit.face,
            cursor_x: cursor.x,
            cursor_y: cursor.y,
            cursor_z: cursor.z,
            inside_block: false,
            world_border_hit: false,
            sequence: VarInt(sequence),
        });
        if swings_hand {
            swings.write(SwingTrigger { hand });
        }
    }
    delay.0 = USE_ITEM_DELAY;
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_world::block_target::EntityHit;
    use std::collections::HashSet;

    const STONE: BlockPos = BlockPos::new(0, 0, 0);
    const OTHER: BlockPos = BlockPos::new(1, 0, 0);

    #[derive(Default)]
    struct Fake {
        solid: HashSet<BlockPos>,
        stays: bool,
        piercing: bool,
        using_item: bool,
        sequence: i32,
        rate: f32,
        slot: u8,
        item_key: u64,
        crack: Option<(BlockPos, u8)>,
        sent: Vec<Outgoing>,
    }

    impl BreakWorld for Fake {
        fn is_air(&self, pos: BlockPos) -> bool {
            !self.solid.contains(&pos)
        }

        fn predict_break(&mut self, pos: BlockPos) -> i32 {
            if !self.stays {
                self.solid.remove(&pos);
            }
            self.sequence += 1;
            self.sequence
        }

        fn next_sequence(&mut self) -> i32 {
            self.sequence += 1;
            self.sequence
        }

        fn break_progress(&self, _pos: BlockPos) -> f32 {
            self.rate
        }

        fn held_slot(&self) -> u8 {
            self.slot
        }

        fn held_item_key(&self) -> u64 {
            self.item_key
        }

        fn set_local_crack(&mut self, pos: BlockPos, stage: u8) {
            self.crack = Some((pos, stage));
        }

        fn clear_local_crack(&mut self) {
            self.crack = None;
        }

        fn send(&mut self, packet: Outgoing) {
            self.sent.push(packet);
        }

        fn holds_piercing_weapon(&self) -> bool {
            self.piercing
        }

        fn uses_item(&self) -> bool {
            self.using_item
        }
    }

    impl Fake {
        fn with(solid: &[BlockPos], stays: bool) -> Fake {
            Fake {
                solid: solid.iter().copied().collect(),
                stays,
                ..Fake::default()
            }
        }

        fn take(&mut self) -> Vec<Outgoing> {
            std::mem::take(&mut self.sent)
        }
    }

    fn hit(pos: BlockPos) -> Option<Target> {
        Some(Target::Block(BlockHit {
            pos,
            face: Direction::Up,
            point: pos.as_ivec3().as_dvec3(),
        }))
    }

    fn hit_face(pos: BlockPos, face: Direction) -> Option<Target> {
        Some(Target::Block(BlockHit {
            pos,
            face,
            point: pos.as_ivec3().as_dvec3(),
        }))
    }

    fn press() -> AttackInput {
        AttackInput {
            presses: 1,
            down: true,
            screen_open: false,
        }
    }

    fn hold() -> AttackInput {
        AttackInput {
            presses: 0,
            ..press()
        }
    }

    fn start(pos: BlockPos, sequence: i32) -> Outgoing {
        Outgoing::Start {
            pos,
            face: Direction::Up,
            sequence,
        }
    }

    fn start_ticks(stays: bool) -> Vec<usize> {
        let mut world = Fake::with(&[STONE], stays);
        let mut attack = Attack::default();
        let mut ticks = Vec::new();
        for tick in 0..13 {
            let input = if tick == 0 { press() } else { hold() };
            world.solid.insert(STONE);
            attack.tick(input, hit(STONE), GameMode::Creative, &mut world);
            if world
                .take()
                .iter()
                .any(|packet| matches!(packet, Outgoing::Start { .. }))
            {
                ticks.push(tick);
            }
        }
        ticks
    }

    #[test]
    fn cbk_inp_003_a_press_and_a_hold_do_nothing_while_the_player_uses_an_item() {
        for (input, mode) in [
            (press(), GameMode::Survival),
            (press(), GameMode::Creative),
            (hold(), GameMode::Creative),
        ] {
            let mut world = Fake::with(&[STONE], false);
            world.using_item = true;
            Attack::default().tick(input, hit(STONE), mode, &mut world);
            assert_eq!(world.take(), [], "{input:?} in {mode:?}");
            assert!(world.solid.contains(&STONE));
        }
    }

    #[test]
    fn cbk_cre_004_a_hold_starts_a_break_every_six_ticks() {
        assert_eq!(start_ticks(false), [0, 6, 12]);
    }

    #[test]
    fn cbk_cre_004_a_press_that_leaves_a_block_makes_the_first_interval_five_ticks() {
        assert_eq!(start_ticks(true), [0, 5, 11]);
    }

    #[test]
    fn cbk_cre_001_a_press_sends_the_start_and_then_the_punch() {
        let mut world = Fake::with(&[STONE], false);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Creative, &mut world);
        assert_eq!(world.take(), [start(STONE, 1), Outgoing::Punch]);

        let mut stays = Fake::with(&[STONE], true);
        Attack::default().tick(press(), hit(STONE), GameMode::Creative, &mut stays);
        assert_eq!(
            stays.take(),
            [start(STONE, 1), Outgoing::Punch, Outgoing::Punch],
            "the hold of the same tick swings again"
        );
    }

    #[test]
    fn cbk_inp_005_a_piercing_weapon_stabs_and_neither_breaks_nor_punches() {
        let mut world = Fake::with(&[STONE], false);
        world.piercing = true;
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Creative, &mut world);
        attack.tick(hold(), hit(STONE), GameMode::Creative, &mut world);
        assert_eq!(world.take(), vec![Outgoing::Stab]);
        assert!(!world.is_air(STONE));
    }

    #[test]
    fn cbk_cre_003_a_miss_does_not_count_down_the_break_delay() {
        let mut world = Fake::with(&[STONE, OTHER], false);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Creative, &mut world);
        world.take();
        for _ in 0..10 {
            attack.tick(hold(), None, GameMode::Creative, &mut world);
        }
        assert_eq!(world.take(), []);
        for _ in 0..5 {
            attack.tick(hold(), hit(OTHER), GameMode::Creative, &mut world);
        }
        assert_eq!(world.take(), [Outgoing::Punch; 5]);
        attack.tick(hold(), hit(OTHER), GameMode::Creative, &mut world);
        assert_eq!(world.take(), [start(OTHER, 2), Outgoing::Punch]);
    }

    #[test]
    fn cbk_cre_007_a_second_press_on_the_broken_block_only_swings() {
        let mut world = Fake::with(&[STONE], false);
        let input = AttackInput {
            presses: 2,
            ..press()
        };
        Attack::default().tick(input, hit(STONE), GameMode::Creative, &mut world);
        assert_eq!(
            world.take(),
            [start(STONE, 1), Outgoing::Punch, Outgoing::Punch]
        );
    }

    #[test]
    fn cbk_inp_008_a_spectator_press_sends_only_the_spectator_action() {
        let mut world = Fake::with(&[STONE], false);
        let mut attack = Attack::default();
        let pig = Some(Target::Entity(EntityHit {
            entity: Entity::PLACEHOLDER,
            point: DVec3::ZERO,
        }));
        attack.tick(press(), pig, GameMode::Spectator, &mut world);
        attack.tick(press(), hit(STONE), GameMode::Spectator, &mut world);
        attack.tick(press(), None, GameMode::Spectator, &mut world);
        attack.tick(hold(), pig, GameMode::Spectator, &mut world);
        assert_eq!(
            world.take(),
            [
                Outgoing::Spectate(Some(Entity::PLACEHOLDER)),
                Outgoing::Spectate(None),
                Outgoing::Spectate(None),
            ]
        );
    }

    #[test]
    fn cbk_inp_004_a_press_on_an_entity_attacks_it_and_swings_and_the_hold_does_not_repeat() {
        let mut world = Fake::default();
        let mut attack = Attack::default();
        let pig = Some(Target::Entity(EntityHit {
            entity: Entity::PLACEHOLDER,
            point: DVec3::ZERO,
        }));
        let attacked = [Outgoing::Attack(Entity::PLACEHOLDER), Outgoing::Punch];
        attack.tick(press(), pig, GameMode::Survival, &mut world);
        attack.tick(hold(), pig, GameMode::Survival, &mut world);
        assert_eq!(world.take(), attacked);
        attack.tick(press(), pig, GameMode::Survival, &mut world);
        assert_eq!(world.take(), attacked, "an attack starts no miss cooldown");
    }

    #[test]
    fn atk_kb_003_only_an_attack_with_knockback_slows_the_attacker_and_stops_its_sprint() {
        let velocity = DVec3::new(1.0, 0.5, -1.0);
        let slowed = DVec3::new(0.6, 0.5, -0.6);
        for (sprinting, attack_knockback, expected) in [
            (false, 0.0, velocity),
            (true, 0.0, slowed),
            (false, 1.0, slowed),
        ] {
            let mut attacker = PlayerState::default();
            attacker.body.velocity = velocity;
            attacker.sprint0 = sprinting;
            knock_back_attacker(&mut attacker, attack_knockback);
            assert_eq!(
                (attacker.body.velocity, attacker.sprint0),
                (expected, false),
                "sprinting {sprinting}, attack knockback {attack_knockback}"
            );
        }
    }

    #[test]
    fn cbk_inp_007_after_a_screen_the_input_is_dead_until_it_is_released() {
        let mut world = Fake::with(&[STONE], false);
        let mut attack = Attack::default();
        let screen = AttackInput {
            screen_open: true,
            ..hold()
        };
        attack.tick(screen, hit(STONE), GameMode::Creative, &mut world);
        attack.tick(press(), hit(STONE), GameMode::Creative, &mut world);
        attack.tick(hold(), hit(STONE), GameMode::Creative, &mut world);
        assert_eq!(world.take(), []);

        attack.tick(
            AttackInput::default(),
            hit(STONE),
            GameMode::Creative,
            &mut world,
        );
        attack.tick(press(), hit(STONE), GameMode::Creative, &mut world);
        assert_eq!(world.take(), [start(STONE, 1), Outgoing::Punch]);
    }

    fn assert_break_speed_factors() {
        let base = BreakSpeedInputs {
            hardness: 1.5,
            item_speed: 4.0,
            can_harvest: true,
            mining_efficiency: 5.0,
            block_break_speed: 1.0,
            submerged_mining_speed: 0.2,
            eyes_in_water: false,
            on_ground: true,
            effects: MiningEffects::default(),
        };
        assert_eq!(
            break_progress_per_tick(&BreakSpeedInputs {
                hardness: -1.0,
                ..base
            }),
            0.0
        );
        assert_eq!(
            break_progress_per_tick(&BreakSpeedInputs {
                hardness: 0.0,
                ..base
            }),
            1.0
        );
        assert!((break_progress_per_tick(&base) - (9.0 / 1.5 / 30.0)).abs() < 1e-6);
        assert!(
            (break_progress_per_tick(&BreakSpeedInputs {
                item_speed: 1.0,
                can_harvest: false,
                ..base
            }) - (1.0 / 1.5 / 100.0))
                .abs()
                < 1e-6
        );
        assert!(
            (break_progress_per_tick(&BreakSpeedInputs {
                eyes_in_water: true,
                on_ground: false,
                block_break_speed: 2.0,
                effects: MiningEffects {
                    haste: Some(0),
                    conduit_power: Some(1),
                    mining_fatigue: Some(0),
                },
                ..base
            }) - (9.0 * 1.4 * 0.3 * 2.0 * 0.2 / 5.0 / 1.5 / 30.0))
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn survival_break_progress_reaches_one_and_sends_stop_destroy_block() {
        assert_break_speed_factors();

        let mut instant = Fake::with(&[STONE], false);
        instant.rate = 1.0;
        let mut instant_attack = Attack::default();
        instant_attack.tick(press(), hit(STONE), GameMode::Survival, &mut instant);
        assert!(instant.is_air(STONE));
        assert_eq!(instant.take(), [start(STONE, 1), Outgoing::Punch]);
        assert_eq!(instant.crack, None);

        let mut world = Fake::with(&[STONE], false);
        world.rate = 0.25;
        let mut attack = Attack::default();

        attack.tick(press(), hit(STONE), GameMode::Survival, &mut world);
        assert!(!world.is_air(STONE));
        assert_eq!(
            world.take(),
            [start(STONE, 1), Outgoing::Punch, Outgoing::Punch]
        );
        assert_eq!(world.crack, Some((STONE, 2)));

        attack.tick(hold(), hit(STONE), GameMode::Survival, &mut world);
        assert_eq!(world.take(), [Outgoing::Punch]);
        assert_eq!(world.crack, Some((STONE, 5)));

        attack.tick(
            hold(),
            hit_face(STONE, Direction::North),
            GameMode::Survival,
            &mut world,
        );
        assert_eq!(
            world.take(),
            [
                Outgoing::ChangeFace {
                    pos: STONE,
                    face: Direction::North,
                },
                Outgoing::Punch,
            ]
        );
        assert_eq!(world.crack, Some((STONE, 7)));

        attack.tick(
            hold(),
            hit_face(STONE, Direction::North),
            GameMode::Survival,
            &mut world,
        );
        assert!(world.is_air(STONE));
        assert_eq!(
            world.take(),
            [
                Outgoing::Stop {
                    pos: STONE,
                    face: Direction::North,
                    sequence: 2,
                },
                Outgoing::Punch,
            ]
        );
        assert_eq!(world.crack, None);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(attack.progress(), 0.0);
    }

    #[test]
    fn slot_change_target_switch_or_teleport_aborts_break_and_clears_crack() {
        let mut world = Fake::with(&[STONE, OTHER], false);
        world.rate = 0.25;
        let mut attack = Attack::default();

        attack.tick(press(), hit(STONE), GameMode::Survival, &mut world);
        world.take();
        assert_eq!(world.crack, Some((STONE, 2)));

        attack.tick(
            AttackInput::default(),
            hit(STONE),
            GameMode::Survival,
            &mut world,
        );
        assert_eq!(
            world.take(),
            [Outgoing::Abort {
                pos: STONE,
                face: Direction::Down,
            }]
        );
        assert_eq!(world.crack, None);

        attack.tick(press(), hit(STONE), GameMode::Survival, &mut world);
        world.take();
        assert_eq!(world.crack, Some((STONE, 2)));
        attack.tick(hold(), hit(OTHER), GameMode::Survival, &mut world);
        assert_eq!(
            world.take(),
            [
                Outgoing::Abort {
                    pos: STONE,
                    face: Direction::Up,
                },
                start(OTHER, 3),
                Outgoing::Punch,
            ]
        );
        assert_eq!(world.crack, None);

        attack.tick(hold(), hit(OTHER), GameMode::Survival, &mut world);
        world.take();
        assert_eq!(world.crack, Some((OTHER, 2)));
        world.slot = 1;
        attack.tick(hold(), hit(OTHER), GameMode::Survival, &mut world);
        assert_eq!(
            world.take(),
            [
                Outgoing::Abort {
                    pos: OTHER,
                    face: Direction::Up,
                },
                start(OTHER, 4),
                Outgoing::Punch,
            ]
        );
        assert_eq!(world.crack, None);

        attack.tick(hold(), hit(OTHER), GameMode::Survival, &mut world);
        world.take();
        assert_eq!(world.crack, Some((OTHER, 2)));
        attack.tick(hold(), None, GameMode::Survival, &mut world);
        assert_eq!(
            world.take(),
            [Outgoing::Abort {
                pos: OTHER,
                face: Direction::Down,
            }]
        );
        assert_eq!(world.crack, None);

        attack.tick(press(), hit(STONE), GameMode::Survival, &mut world);
        world.take();
        assert_eq!(world.crack, Some((STONE, 2)));
        attack.abort(&mut world);
        assert_eq!(
            world.take(),
            [Outgoing::Abort {
                pos: STONE,
                face: Direction::Down,
            }]
        );
        assert_eq!(world.crack, None);
    }

    #[test]
    fn mid_break_transitions_abort_and_clear_crack() {
        let start_mid_break = || {
            let mut world = Fake::with(&[STONE], false);
            world.rate = 0.25;
            let mut attack = Attack::default();
            attack.tick(press(), hit(STONE), GameMode::Survival, &mut world);
            world.take();
            assert_eq!(world.crack, Some((STONE, 2)));
            (attack, world)
        };

        let abort_down = Outgoing::Abort {
            pos: STONE,
            face: Direction::Down,
        };

        let (mut attack, mut world) = start_mid_break();
        world.piercing = true;
        attack.tick(hold(), hit(STONE), GameMode::Survival, &mut world);
        assert_eq!(world.take(), [abort_down]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);

        let (mut attack, mut world) = start_mid_break();
        world.using_item = true;
        attack.tick(hold(), hit(STONE), GameMode::Survival, &mut world);
        assert_eq!(world.take(), [abort_down]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);

        let (mut attack, mut world) = start_mid_break();
        attack.tick(hold(), hit(STONE), GameMode::Spectator, &mut world);
        assert_eq!(world.take(), [abort_down]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);

        let (mut attack, mut world) = start_mid_break();
        attack.tick(hold(), hit(STONE), GameMode::Creative, &mut world);
        assert_eq!(world.take(), [abort_down, start(STONE, 2), Outgoing::Punch]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);

        let (mut attack, mut world) = start_mid_break();
        attack.tick(hold(), hit(STONE), GameMode::Adventure, &mut world);
        assert_eq!(world.take(), [abort_down]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);

        let (mut attack, mut world) = start_mid_break();
        world.piercing = true;
        attack.tick(press(), hit(STONE), GameMode::Survival, &mut world);
        assert_eq!(world.take(), [abort_down, Outgoing::Stab]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);

        let (mut attack, mut world) = start_mid_break();
        attack.tick(press(), None, GameMode::Survival, &mut world);
        assert_eq!(world.take(), [abort_down, Outgoing::Punch]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);

        let (mut attack, mut world) = start_mid_break();
        attack.miss_cooldown = 3;
        attack.tick(hold(), hit(STONE), GameMode::Survival, &mut world);
        assert_eq!(world.take(), [abort_down]);
        assert_eq!(attack.active_pos(), None);
        assert_eq!(world.crack, None);
    }

    #[test]
    fn remote_block_destruction_picks_highest_stage_and_expires_after_400_ticks() {
        let mut cracks = BlockCracks::default();
        cracks.set_camera(DVec3::new(0.5, 0.5, 0.5));

        cracks.record_remote(10, STONE, 3, 100);
        cracks.record_remote(20, STONE, 6, 100);
        assert_eq!(cracks.stage_at(STONE), Some(6));
        assert_eq!(cracks.breaker_at(STONE), Some((6, 20)));

        cracks.record_remote(30, STONE, 6, 100);
        assert_eq!(cracks.breaker_at(STONE), Some((6, 30)));

        cracks.record_remote(30, OTHER, 4, 100);
        assert_eq!(cracks.breaker_at(STONE), Some((6, 20)));
        assert_eq!(cracks.stage_at(OTHER), Some(4));

        cracks.record_remote(20, STONE, -1, 120);
        assert_eq!(cracks.breaker_at(STONE), Some((3, 10)));

        cracks.record_remote(10, STONE, 10, 120);
        assert_eq!(cracks.stage_at(STONE), None);

        cracks.set_local(99, STONE, 5);
        cracks.record_remote(50, BlockPos::new(40, 0, 0), 7, 120);
        let listed: Vec<ActiveCrack> = cracks.iter().collect();
        assert_eq!(
            listed,
            vec![
                ActiveCrack {
                    pos: STONE,
                    stage: 5,
                },
                ActiveCrack {
                    pos: OTHER,
                    stage: 4,
                },
            ]
        );

        cracks.expire_stale(500);
        assert_eq!(cracks.stage_at(OTHER), Some(4));
        cracks.expire_stale(505);
        assert_eq!(cracks.stage_at(OTHER), Some(4));
        cracks.expire_stale(520);
        assert_eq!(cracks.stage_at(OTHER), None);
        assert_eq!(cracks.stage_at(STONE), Some(5));
    }

    #[cfg(not(target_family = "wasm"))]
    fn stone_break_test_app() -> (
        mcrs_minecraft_client_session_fixtures::Joined,
        Entity,
        Entity,
    ) {
        use mcrs_minecraft_client_column::{Column, Section};
        use mcrs_minecraft_engine_entity::Rotation;
        use mcrs_minecraft_entity_visual::{ClientEntity, Motion, Placement};
        use mcrs_minecraft_protocol::uuid::Uuid;
        use mcrs_minecraft_volume::ColumnLayout;
        use mcrs_voxel::{ColumnPos, LocalPos};

        let definitions = mcrs_minecraft_registry_fixtures::blocks();
        let stone = definitions.default_state_of(Block::Stone.id());
        let extent = ColumnLayout::new(0, 2).unwrap();
        let mut columns = ColumnStore::default();
        columns.enter(extent);
        let section = Section {
            blocks: Box::new([stone; LocalPos::COUNT]),
            biomes: mcrs_minecraft_chunk::PalettedContainer::Homogeneous(0),
            states: vec![AIR, stone],
        };
        columns.insert(
            ColumnPos::new(0, 0),
            Column::unlit(0, vec![Some(section), None]),
        );

        let mut app = App::new();
        app.add_plugins(BlockBreakingPlugin);
        let player = app
            .world_mut()
            .spawn((
                Player,
                PhysicsTransform {
                    translation: DVec3::new(0.5, 16.0, 0.5),
                    rotation: Rotation::new(0.0, 0.0),
                },
                PlayerGameMode(GameMode::Survival),
                AttributeInstances::new(
                    mcrs_minecraft_entity::attribute_bases(EntityType::Player).unwrap(),
                ),
                Selected(0),
            ))
            .id();
        let pig = app
            .world_mut()
            .spawn((
                ClientEntity {
                    network_id: 42,
                    uuid: Uuid::from_u128(42),
                    kind: EntityType::Pig,
                },
                Motion::new(
                    Placement::new(DVec3::new(0.5, 17.0, 2.0), 0.0, 0.0),
                    DVec3::ZERO,
                ),
                SyncedData::default(),
            ))
            .id();
        app.insert_resource(definitions.clone())
            .insert_resource(columns)
            .init_resource::<BlockPredictions>();
        let joined = mcrs_minecraft_client_session_fixtures::joined(app).unwrap();
        (joined, player, pig)
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn swing_trigger_fires_on_attack_and_breaking_ticks() {
        use mcrs_minecraft_engine_entity::Rotation;

        let (mut joined, player, pig) = stone_break_test_app();
        let mut cursor = joined
            .app
            .world()
            .resource::<Messages<SwingTrigger>>()
            .get_cursor();
        let mut drain_swings = |app: &App| -> Vec<SwingTrigger> {
            let messages = app.world().resource::<Messages<SwingTrigger>>();
            cursor.read(messages).copied().collect()
        };

        *joined.app.world_mut().resource_mut::<AttackInput>() = press();
        joined.app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            drain_swings(&joined.app),
            vec![SwingTrigger { hand: Hand::Main }],
            "entity attack fires one swing"
        );

        joined.app.world_mut().despawn(pig);
        joined
            .app
            .world_mut()
            .get_mut::<PhysicsTransform>(player)
            .unwrap()
            .rotation = Rotation::new(0.0, 90.0);

        *joined.app.world_mut().resource_mut::<AttackInput>() = press();
        joined.app.world_mut().run_schedule(FixedUpdate);
        let press_swings = drain_swings(&joined.app);
        assert!(
            !press_swings.is_empty()
                && press_swings
                    .iter()
                    .all(|trigger| trigger.hand == Hand::Main),
            "starting survival break swings main hand"
        );
        assert_eq!(
            joined.app.world().resource::<Attack>().active_pos(),
            Some(BlockPos::new(0, 15, 0)),
            "survival break targets stone below player"
        );

        *joined.app.world_mut().resource_mut::<AttackInput>() = hold();
        joined.app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            drain_swings(&joined.app),
            vec![SwingTrigger { hand: Hand::Main }],
            "periodic survival breaking tick swings main hand"
        );

        joined
            .app
            .world_mut()
            .get_mut::<PlayerGameMode>(player)
            .unwrap()
            .0 = GameMode::Spectator;
        *joined.app.world_mut().resource_mut::<AttackInput>() = press();
        joined.app.world_mut().run_schedule(FixedUpdate);
        assert!(
            drain_swings(&joined.app).is_empty(),
            "spectator mode emits no swing"
        );
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn teleport_and_block_destruction_packets_update_break_and_cracks() {
        use mcrs_minecraft_client_connection::ConnectionEnd;
        use mcrs_minecraft_client_session_fixtures::receive;
        use mcrs_minecraft_core::Look;
        use mcrs_minecraft_protocol::{Decode, Packet};
        use mcrs_minecraft_protocol_clientbound::PositionFlags;

        let mut app = App::new();
        app.add_plugins(BlockBreakingPlugin)
            .insert_resource(ClientGameTime(Some(100)));
        let mut joined = mcrs_minecraft_client_session_fixtures::joined(app).unwrap();

        receive(
            &mut joined.app,
            joined.connection,
            ClientboundBlockDestruction {
                id: VarInt(77),
                pos: STONE,
                progress: 4,
            },
        )
        .unwrap();
        assert_eq!(
            joined.app.world().resource::<BlockCracks>().stage_at(STONE),
            Some(4)
        );

        joined.app.world_mut().resource_mut::<Attack>().active = Some(ActiveBreak {
            pos: OTHER,
            face: Direction::Up,
            slot: 0,
            item_key: 0,
            progress: 0.5,
        });
        joined
            .app
            .world_mut()
            .resource_mut::<BlockCracks>()
            .set_local(1, OTHER, 5);

        receive(
            &mut joined.app,
            joined.connection,
            ClientboundPlayerPosition {
                teleport_id: VarInt(1),
                position: DVec3::new(0.0, 64.0, 0.0),
                velocity: DVec3::ZERO,
                look: Look {
                    yaw: 0.0,
                    pitch: 0.0,
                },
                flags: PositionFlags::from_bits_truncate(0),
            },
        )
        .unwrap();
        joined.app.update();

        assert_eq!(joined.app.world().resource::<Attack>().active_pos(), None);
        assert_eq!(
            joined.app.world().resource::<BlockCracks>().stage_at(OTHER),
            None
        );
        let frame = joined.server.next_frame().unwrap();
        assert_eq!(frame.id, ServerboundPlayerAction::ID);
        let decoded = ServerboundPlayerAction::decode(&mut &frame.body[..]).unwrap();
        assert_eq!(decoded.action, PlayerAction::AbortDestroyBlock);
        assert_eq!(decoded.pos, OTHER);
        assert_eq!(decoded.direction, Direction::Down);
        assert_eq!(decoded.sequence, VarInt(0));

        joined.app.world_mut().write_message(ConnectionEnded {
            reason: ConnectionEnd::Left,
        });
        joined.app.update();
        assert_eq!(
            joined.app.world().resource::<BlockCracks>().stage_at(STONE),
            None
        );
    }
}
