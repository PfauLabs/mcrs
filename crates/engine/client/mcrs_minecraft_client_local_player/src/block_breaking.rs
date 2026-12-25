use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags, Blocks};
use mcrs_minecraft_block_break::{Miner, rate as break_rate};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_client_connection::ClientConnection;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_game_mode::{Abilities, GameMode, PlayerGameMode};
use mcrs_minecraft_item_equipment::{
    MiningStats, PiercingWeapon, Tool, refuses_creative_break, refuses_survival_break,
};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::{Kind, PatchEntry};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_player_motion_state::PlayerState;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::{VarInt, WritePacket};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAttack, ServerboundPlayerAction, ServerboundPunch, ServerboundSpectatorAction,
};
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::attack_counter_plugin::{self, AttackCounterPlugin};
use mcrs_minecraft_client_column::AIR;
use mcrs_minecraft_client_column_cache::{BlockPredictions, ColumnStore};
use mcrs_minecraft_client_player::{LocalMotion, LocalPlayerTick, PermissionLevel};
use mcrs_minecraft_client_session::{
    LocalPlayer, LocalPlayerSpawned, SessionSet, session_boundary,
};
use mcrs_minecraft_client_world::attack_input::AttackInput;
use mcrs_minecraft_client_world::block_target::{BlockHit, Reach, Target};
use mcrs_minecraft_client_world::frame_target::{Pickable, Targets, pick};
use mcrs_minecraft_client_world::hotbar_sync::SendSelectedSlot;
use mcrs_minecraft_client_world::scripted_input::ScriptedInput;
use mcrs_minecraft_client_world::{EyeInWater, EyeInWaterSystems, GuiTick};

const BREAK_DELAY: u8 = 5;
const MISS_COOLDOWN: u32 = 10;
const SCREEN_MISS_COOLDOWN: u32 = 10_000;

const OPERATOR_BLOCKS: [Block; 7] = [
    Block::CommandBlock,
    Block::ChainCommandBlock,
    Block::RepeatingCommandBlock,
    Block::StructureBlock,
    Block::Jigsaw,
    Block::TestBlock,
    Block::TestInstanceBlock,
];

pub struct BlockBreakingPlugin;

impl Plugin for BlockBreakingPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AttackCounterPlugin>() {
            app.add_plugins(AttackCounterPlugin);
        }
        app.init_resource::<AttackInput>()
            .init_resource::<Attack>()
            .init_resource::<ScriptedInput>()
            .add_observer(stop_on_teleport)
            .add_observer(stop_on_respawn)
            .add_systems(
                Update,
                reset_on_session_clear
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
            )
            .add_systems(
                FixedUpdate,
                attack
                    .after(SendSelectedSlot)
                    .after(EyeInWaterSystems)
                    .before(LocalPlayerTick),
            )
            .add_systems(
                RunFixedMainLoop,
                stop_on_screen
                    .in_set(RunFixedMainLoopSystems::AfterFixedMainLoop)
                    .run_if(breaks_behind_screen),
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
    ChangeDirection {
        pos: BlockPos,
        face: Direction,
    },
    Abort {
        pos: BlockPos,
        face: Direction,
    },
    Finish {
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

    fn next_sequence(&mut self) -> i32;

    fn predict_break(&mut self, pos: BlockPos) -> i32;

    fn send(&mut self, packet: Outgoing);

    fn break_progress(&self, _pos: BlockPos) -> f32 {
        0.0
    }

    fn main_hand(&self) -> Option<(Kind, &[PatchEntry])> {
        None
    }

    fn holds_piercing_weapon(&self) -> bool {
        false
    }

    fn uses_item(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BreakRules {
    Creative,
    Survival,
    Refused,
}

impl BreakRules {
    fn new(mode: GameMode, creative: bool) -> Self {
        match mode {
            GameMode::Adventure | GameMode::Spectator => Self::Refused,
            GameMode::Creative | GameMode::Survival if creative => Self::Creative,
            GameMode::Creative | GameMode::Survival => Self::Survival,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SurvivalBreak {
    pos: BlockPos,
    face: Direction,
    progress: f32,
}

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Attack {
    break_delay: u8,
    miss_cooldown: u32,
    current: Option<SurvivalBreak>,
    current_item: Option<Kind>,
    current_patch: Vec<PatchEntry>,
}

impl Attack {
    pub fn tick<W: BreakWorld>(
        &mut self,
        input: AttackInput,
        target: Option<Target>,
        mode: GameMode,
        creative: bool,
        world: &mut W,
    ) {
        if input.screen_open {
            self.miss_cooldown = SCREEN_MISS_COOLDOWN;
            self.stop_break(world);
            return;
        }
        let mut broke_at_once = false;
        for _ in 0..input.presses {
            broke_at_once |= self.press(target, mode, creative, world);
        }
        let holds = input.down && !broke_at_once;
        if !holds {
            self.miss_cooldown = 0;
        }
        if self.miss_cooldown == 0 && !world.uses_item() && !world.holds_piercing_weapon() {
            if holds {
                self.hold(target, mode, creative, world);
            } else {
                self.stop_break(world);
            }
        }
        self.miss_cooldown = self.miss_cooldown.saturating_sub(1);
    }

    fn is_current(&self, pos: BlockPos, hand: Option<(Kind, &[PatchEntry])>) -> bool {
        self.current.is_some_and(|current| current.pos == pos) && self.same_item(hand)
    }

    fn same_item(&self, hand: Option<(Kind, &[PatchEntry])>) -> bool {
        match (self.current_item, hand) {
            (Some(kind), Some((hand_kind, patch))) => {
                kind == hand_kind && self.current_patch.as_slice() == patch
            }
            (None, None) => true,
            _ => false,
        }
    }

    fn set_item(&mut self, hand: Option<(Kind, &[PatchEntry])>) {
        let (kind, patch) = hand.unzip();
        self.current_item = kind;
        self.current_patch.clear();
        self.current_patch
            .extend_from_slice(patch.unwrap_or_default());
    }

    fn press<W: BreakWorld>(
        &mut self,
        target: Option<Target>,
        mode: GameMode,
        creative: bool,
        world: &mut W,
    ) -> bool {
        if self.miss_cooldown > 0 || world.uses_item() {
            return false;
        }
        if mode == GameMode::Spectator {
            world.send(Outgoing::Spectate(match target {
                Some(Target::Entity(hit)) => Some(hit.entity),
                _ => None,
            }));
            return false;
        }
        if world.holds_piercing_weapon() {
            world.send(Outgoing::Stab);
            return false;
        }
        let mut broke_at_once = false;
        match target {
            Some(Target::Entity(hit)) => {
                world.send(Outgoing::Attack(hit.entity));
                if creative {
                    self.break_delay = BREAK_DELAY;
                }
            }
            Some(Target::Block(hit)) if !world.is_air(hit.pos) => {
                match BreakRules::new(mode, creative) {
                    BreakRules::Creative => self.start_creative(hit, world),
                    BreakRules::Survival => {
                        if !self.is_current(hit.pos, world.main_hand()) {
                            self.start_survival(hit, world);
                        }
                    }
                    BreakRules::Refused => {}
                }
                broke_at_once = world.is_air(hit.pos);
            }
            _ if mode != GameMode::Creative => self.miss_cooldown = MISS_COOLDOWN,
            _ => {}
        }
        world.send(Outgoing::Punch);
        broke_at_once
    }

    fn hold<W: BreakWorld>(
        &mut self,
        target: Option<Target>,
        mode: GameMode,
        creative: bool,
        world: &mut W,
    ) {
        let Some(Target::Block(hit)) = target else {
            self.stop_break(world);
            return;
        };
        if world.is_air(hit.pos) || mode == GameMode::Spectator {
            return;
        }
        if self.break_delay > 0 {
            self.break_delay -= 1;
        } else {
            match BreakRules::new(mode, creative) {
                BreakRules::Creative => self.start_creative(hit, world),
                BreakRules::Survival => self.continue_survival(hit, world),
                BreakRules::Refused => return,
            }
        }
        world.send(Outgoing::Punch);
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
        if let Some(pos) = self.end_break() {
            world.send(Outgoing::Abort {
                pos,
                face: hit.face,
            });
        }
        let sequence = if world.break_progress(hit.pos) >= 1.0 {
            world.predict_break(hit.pos)
        } else {
            self.set_item(world.main_hand());
            self.current = Some(SurvivalBreak {
                pos: hit.pos,
                face: hit.face,
                progress: 0.0,
            });
            world.next_sequence()
        };
        world.send(Outgoing::Start {
            pos: hit.pos,
            face: hit.face,
            sequence,
        });
    }

    fn continue_survival<W: BreakWorld>(&mut self, hit: BlockHit, world: &mut W) {
        if !self.is_current(hit.pos, world.main_hand()) {
            self.start_survival(hit, world);
            return;
        }
        let rate = world.break_progress(hit.pos);
        let Some(cur) = self.current.as_mut() else {
            return;
        };
        cur.progress += rate;
        if cur.progress >= 1.0 {
            let SurvivalBreak { pos, face, .. } = *cur;
            self.current = None;
            self.break_delay = BREAK_DELAY;
            let sequence = world.predict_break(pos);
            world.send(Outgoing::Finish {
                pos,
                face,
                sequence,
            });
            return;
        }
        if cur.face != hit.face {
            cur.face = hit.face;
            world.send(Outgoing::ChangeDirection {
                pos: cur.pos,
                face: hit.face,
            });
        }
    }

    fn stop_break<W: BreakWorld>(&mut self, world: &mut W) {
        if let Some(pos) = self.end_break() {
            world.send(Outgoing::Abort {
                pos,
                face: Direction::Down,
            });
        }
    }

    fn end_break(&mut self) -> Option<BlockPos> {
        self.current.take().map(|current| current.pos)
    }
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

fn write_abort(connection: &mut ClientConnection, pos: BlockPos, face: Direction) {
    connection.write_packet(&ServerboundPlayerAction {
        action: PlayerAction::AbortDestroyBlock,
        pos,
        direction: face,
        sequence: VarInt(0),
    });
}

fn stop_now(
    attack: &mut Attack,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
) {
    let Some(pos) = attack.end_break() else {
        return;
    };
    if let Some((mut connection, state)) = connection.map(Single::into_inner)
        && *state == ConnectionState::Game
    {
        write_abort(&mut connection, pos, Direction::Down);
    }
}

fn stop_on_teleport(
    _event: On<Received<ClientboundPlayerPosition>>,
    mut attack: ResMut<Attack>,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
) {
    stop_now(&mut attack, connection);
}

fn stop_on_respawn(
    _event: On<LocalPlayerSpawned>,
    mut attack: ResMut<Attack>,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
) {
    stop_now(&mut attack, connection);
}

fn breaks_behind_screen(attack: Res<Attack>, input: Res<AttackInput>) -> bool {
    input.screen_open && attack.current.is_some()
}

fn stop_on_screen(
    mut attack: ResMut<Attack>,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
) {
    stop_now(&mut attack, connection);
}

fn reset_on_session_clear(mut attack: ResMut<Attack>) {
    attack.set_if_neq(Attack::default());
}

struct ClientWorld<'a, 'w, 's> {
    targets: &'a Query<'w, 's, Targets, Pickable>,
    attacker: Option<Mut<'a, LocalMotion>>,
    attack_knockback: f32,
    miner: Miner,
    counter: Option<Mut<'a, AttackCounter>>,
    tick: Option<&'a GuiTick>,
    store: Mut<'a, ColumnStore>,
    predictions: Mut<'a, BlockPredictions>,
    blocks: &'a BlockDefinitions,
    registries: Option<&'a Registries>,
    connection: &'a mut ClientConnection,
    hand: Hand<'a>,
    operator: bool,
    using_item: bool,
}

#[derive(Default)]
struct Hand<'a> {
    item: Option<(Kind, &'a [PatchEntry])>,
    tool: Option<Tool<'a>>,
    refuses_break: bool,
    piercing: bool,
}

impl<'a> Hand<'a> {
    fn new(view: &'a StackWithTable<'a, ItemTable>, creative: bool) -> Self {
        let tool: Option<Tool<'a>> = view.get();
        let piercing: Option<PiercingWeapon> = view.get();
        Self {
            item: Some((view.kind(), view.patch())),
            tool,
            refuses_break: if creative {
                refuses_creative_break(view.kind(), tool)
            } else {
                refuses_survival_break(view.kind())
            },
            piercing: piercing.is_some(),
        }
    }
}

impl BreakWorld for ClientWorld<'_, '_, '_> {
    fn is_air(&self, pos: BlockPos) -> bool {
        self.store.block_or_air(pos) == AIR
    }

    fn next_sequence(&mut self) -> i32 {
        self.predictions.next_sequence()
    }

    fn predict_break(&mut self, pos: BlockPos) -> i32 {
        let sequence = self.predictions.next_sequence();
        let Ok(old) = self.store.block(pos) else {
            return sequence;
        };
        let refused =
            self.hand.refuses_break || is_operator_block(self.blocks, old) && !self.operator;
        if old == AIR || refused {
            return sequence;
        }
        if let Some(replaced) = self.store.set_block(pos, broken_state(self.blocks, old)) {
            self.predictions.record(sequence, pos, replaced);
        }
        sequence
    }

    fn break_progress(&self, pos: BlockPos) -> f32 {
        let Ok(state) = self.store.block(pos) else {
            return 0.0;
        };
        let data = self.blocks.state(state);
        let tags = self.registries.and_then(Registries::tags::<Block>);
        let stats = self
            .hand
            .tool
            .zip(self.blocks.block_index(state))
            .map_or(MiningStats::EMPTY_HAND, |(tool, block)| {
                tool.mining_stats(block, tags.as_ref())
            });
        let harvests = stats.correct_for_drops
            || !data
                .flags
                .contains(BlockStateFlags::REQUIRES_CORRECT_TOOL_FOR_DROPS);
        let miner = Miner {
            item_speed: stats.speed,
            harvests,
            ..self.miner
        };
        break_rate(data.hardness, &miner)
    }

    fn main_hand(&self) -> Option<(Kind, &[PatchEntry])> {
        self.hand.item
    }

    fn holds_piercing_weapon(&self) -> bool {
        self.hand.piercing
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
            Outgoing::ChangeDirection { pos, face } => {
                self.connection.write_packet(&ServerboundPlayerAction {
                    action: PlayerAction::ChangeDestroyDirection,
                    pos,
                    direction: face,
                    sequence: VarInt(0),
                });
            }
            Outgoing::Abort { pos, face } => write_abort(self.connection, pos, face),
            Outgoing::Finish {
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
                self.reset_counter();
            }
        }
    }
}

impl ClientWorld<'_, '_, '_> {
    fn reset_counter(&mut self) {
        if let Some(counter) = self.counter.as_mut() {
            attack_counter_plugin::reset(counter.reborrow(), self.tick);
        }
    }
}

fn attack(
    mut input: ResMut<AttackInput>,
    mut attack: ResMut<Attack>,
    scripted: Res<ScriptedInput>,
    player: Single<
        (
            &PhysicsTransform,
            Option<&mut LocalMotion>,
            Option<&Attributes>,
            Option<&PlayerGameMode>,
            Option<&Abilities>,
            Option<&PermissionLevel>,
            Option<&mut AttackCounter>,
            Option<&Slots>,
            Option<&Selected>,
            Option<&SyncedData>,
            Option<&EyeInWater>,
        ),
        With<LocalPlayer>,
    >,
    stacks: Option<Stacks>,
    tick: Option<Res<GuiTick>>,
    connection: Option<Single<(&mut ClientConnection, &ConnectionState)>>,
    blocks: Option<Res<Blocks>>,
    store: Option<ResMut<ColumnStore>>,
    predictions: Option<ResMut<BlockPredictions>>,
    registries: Option<Res<CurrentRegistries>>,
    targets: Query<Targets, Pickable>,
) {
    let input = if input.presses != 0 || input.screen_opened {
        input.take()
    } else {
        *input
    }
    .with(scripted.attack);
    let (
        transform,
        motion,
        attributes,
        mode,
        abilities,
        permission,
        counter,
        slots,
        selected,
        synced,
        eye_in_water,
    ) = player.into_inner();
    let (Some(reach), Some(connection), Some(mode), Some(blocks), Some(store), Some(predictions)) = (
        attributes
            .map(Attributes::instances)
            .and_then(Reach::from_instances),
        connection,
        mode,
        blocks,
        store,
        predictions,
    ) else {
        return;
    };
    let (mut connection, state) = connection.into_inner();
    if *state != ConnectionState::Game {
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
    let on_ground = motion
        .as_deref()
        .is_none_or(|motion| motion.0.body.flags.on_ground);
    let instances = attributes.map(Attributes::instances);
    let miner = Miner {
        on_ground,
        eyes_in_water: eye_in_water.is_some_and(|eye| eye.0),
        ..Miner::with_attributes(instances)
    };
    let hand_view = slots
        .zip(selected)
        .and_then(|(slots, selected)| slots.get(usize::from(selected.0)))
        .and_then(|stack| stacks.as_ref()?.view(stack));
    let creative = abilities.map_or(mode.0 == GameMode::Creative, |abilities| {
        abilities.instant_build
    });
    let mut world = ClientWorld {
        targets: &targets,
        attacker: motion,
        attack_knockback: instances
            .and_then(|instances| instances.value(Attribute::AttackKnockback))
            .unwrap_or(0.0) as f32,
        miner,
        counter,
        tick: tick.as_deref(),
        store: store.into(),
        predictions: predictions.into(),
        blocks: &blocks,
        registries: registries.as_deref().map(|registries| &**registries),
        connection: &mut connection,
        operator: creative
            && permission.is_some_and(|permission| *permission >= PermissionLevel::GAMEMASTERS),
        hand: hand_view
            .as_ref()
            .map_or_else(Hand::default, |view| Hand::new(view, creative)),
        using_item: synced.is_some_and(SyncedData::is_using_item),
    };
    attack.tick(input, target, mode.0, creative, &mut world);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_world::block_target::EntityHit;
    use std::collections::{HashMap, HashSet};

    const STONE: BlockPos = BlockPos::new(0, 0, 0);
    const OTHER: BlockPos = BlockPos::new(1, 0, 0);

    #[derive(Default)]
    struct Fake {
        solid: HashSet<BlockPos>,
        rates: HashMap<BlockPos, f32>,
        stays: bool,
        hand: Option<(Kind, Vec<PatchEntry>)>,
        piercing: bool,
        using_item: bool,
        sequence: i32,
        sent: Vec<Outgoing>,
    }

    impl BreakWorld for Fake {
        fn is_air(&self, pos: BlockPos) -> bool {
            !self.solid.contains(&pos)
        }

        fn next_sequence(&mut self) -> i32 {
            self.sequence += 1;
            self.sequence
        }

        fn predict_break(&mut self, pos: BlockPos) -> i32 {
            if !self.stays {
                self.solid.remove(&pos);
            }
            self.sequence += 1;
            self.sequence
        }

        fn send(&mut self, packet: Outgoing) {
            self.sent.push(packet);
        }

        fn break_progress(&self, pos: BlockPos) -> f32 {
            self.rates.get(&pos).copied().unwrap_or(0.0)
        }

        fn main_hand(&self) -> Option<(Kind, &[PatchEntry])> {
            self.hand
                .as_ref()
                .map(|(kind, patch)| (*kind, patch.as_slice()))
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
        hit_face(pos, Direction::Up)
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
            ..AttackInput::default()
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

    fn abort(pos: BlockPos) -> Outgoing {
        Outgoing::Abort {
            pos,
            face: Direction::Down,
        }
    }

    fn finish(pos: BlockPos, sequence: i32) -> Outgoing {
        Outgoing::Finish {
            pos,
            face: Direction::Up,
            sequence,
        }
    }

    fn progress(attack: &Attack) -> Option<(BlockPos, f32)> {
        attack
            .current
            .map(|current| (current.pos, current.progress))
    }

    fn start_ticks(stays: bool) -> Vec<usize> {
        let mut world = Fake::with(&[STONE], stays);
        let mut attack = Attack::default();
        let mut ticks = Vec::new();
        for tick in 0..13 {
            let input = if tick == 0 { press() } else { hold() };
            world.solid.insert(STONE);
            attack.tick(input, hit(STONE), GameMode::Creative, true, &mut world);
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
        for (input, mode, creative) in [
            (press(), GameMode::Survival, false),
            (press(), GameMode::Creative, true),
            (hold(), GameMode::Creative, true),
        ] {
            let mut world = Fake::with(&[STONE], false);
            world.using_item = true;
            Attack::default().tick(input, hit(STONE), mode, creative, &mut world);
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
    fn cbk_inp_001_creative_flag_controls_breaking_while_mode_controls_miss_cooldown() {
        let mut world = Fake::with(&[STONE], false);
        let mut attack = Attack::default();
        attack.tick(press(), None, GameMode::Survival, true, &mut world);
        assert_eq!(world.take(), [Outgoing::Punch]);
        attack.tick(press(), hit(STONE), GameMode::Survival, true, &mut world);
        assert_eq!(world.take(), []);
        assert!(world.solid.contains(&STONE));

        let mut world = Fake::with(&[STONE], false);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, true, &mut world);
        assert_eq!(world.take(), [start(STONE, 1), Outgoing::Punch]);
        assert!(!world.solid.contains(&STONE));
    }

    #[test]
    fn cbk_cre_001_a_press_sends_the_start_and_then_the_punch() {
        let mut world = Fake::with(&[STONE], false);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Creative, true, &mut world);
        assert_eq!(world.take(), [start(STONE, 1), Outgoing::Punch]);

        let mut stays = Fake::with(&[STONE], true);
        Attack::default().tick(press(), hit(STONE), GameMode::Creative, true, &mut stays);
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
        attack.tick(press(), hit(STONE), GameMode::Creative, true, &mut world);
        attack.tick(hold(), hit(STONE), GameMode::Creative, true, &mut world);
        assert_eq!(world.take(), vec![Outgoing::Stab]);
        assert!(!world.is_air(STONE));
    }

    #[test]
    fn cbk_cre_003_a_miss_does_not_count_down_the_break_delay() {
        let mut world = Fake::with(&[STONE, OTHER], false);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Creative, true, &mut world);
        world.take();
        for _ in 0..10 {
            attack.tick(hold(), None, GameMode::Creative, true, &mut world);
        }
        assert_eq!(world.take(), []);
        for _ in 0..5 {
            attack.tick(hold(), hit(OTHER), GameMode::Creative, true, &mut world);
        }
        assert_eq!(world.take(), [Outgoing::Punch; 5]);
        attack.tick(hold(), hit(OTHER), GameMode::Creative, true, &mut world);
        assert_eq!(world.take(), [start(OTHER, 2), Outgoing::Punch]);
    }

    #[test]
    fn cbk_cre_007_a_second_press_on_the_broken_block_only_swings() {
        let mut world = Fake::with(&[STONE], false);
        let input = AttackInput {
            presses: 2,
            ..press()
        };
        Attack::default().tick(input, hit(STONE), GameMode::Creative, true, &mut world);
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
        attack.tick(press(), pig, GameMode::Spectator, false, &mut world);
        attack.tick(press(), hit(STONE), GameMode::Spectator, false, &mut world);
        attack.tick(press(), None, GameMode::Spectator, false, &mut world);
        attack.tick(hold(), pig, GameMode::Spectator, false, &mut world);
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
        attack.tick(press(), pig, GameMode::Survival, false, &mut world);
        attack.tick(hold(), pig, GameMode::Survival, false, &mut world);
        assert_eq!(world.take(), attacked);
        attack.tick(press(), pig, GameMode::Survival, false, &mut world);
        assert_eq!(world.take(), attacked, "an attack starts no miss cooldown");
    }

    #[test]
    fn cbk_inp_009_adventure_press_only_punches_with_each_creative_flag() {
        for creative in [false, true] {
            let mut world = Fake::with(&[STONE], false);
            world.rates.insert(STONE, 1.0);
            let mut attack = Attack::default();
            attack.tick(
                press(),
                hit(STONE),
                GameMode::Adventure,
                creative,
                &mut world,
            );
            assert_eq!(world.take(), [Outgoing::Punch], "creative flag: {creative}");
            assert!(world.solid.contains(&STONE), "creative flag: {creative}");
        }
    }

    #[test]
    fn cbk_srv_001_instant_survival_break_breaks_on_press_without_hold() {
        let mut world = Fake::with(&[STONE], false);
        world.rates.insert(STONE, 1.0);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        assert_eq!(world.take(), [start(STONE, 1), Outgoing::Punch]);
        assert!(!world.solid.contains(&STONE));
        assert_eq!(attack.current, None);
    }

    #[test]
    fn cbk_srv_002_004_005_full_survival_dig_face_change_finish_and_delay() {
        let mut world = Fake::with(&[STONE, OTHER], false);
        world.rates.insert(STONE, 0.35);
        world.rates.insert(OTHER, 0.5);
        let mut attack = Attack::default();

        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        assert_eq!(
            world.take(),
            [start(STONE, 1), Outgoing::Punch, Outgoing::Punch]
        );
        assert_eq!(progress(&attack), Some((STONE, 0.35)));

        attack.tick(
            hold(),
            hit_face(STONE, Direction::North),
            GameMode::Survival,
            false,
            &mut world,
        );
        assert_eq!(
            world.take(),
            [
                Outgoing::ChangeDirection {
                    pos: STONE,
                    face: Direction::North,
                },
                Outgoing::Punch,
            ]
        );
        assert_eq!(progress(&attack), Some((STONE, 0.7)));

        attack.tick(
            hold(),
            hit_face(STONE, Direction::North),
            GameMode::Survival,
            false,
            &mut world,
        );
        assert_eq!(
            world.take(),
            [
                Outgoing::Finish {
                    pos: STONE,
                    face: Direction::North,
                    sequence: 2,
                },
                Outgoing::Punch,
            ]
        );
        assert!(!world.solid.contains(&STONE));
        assert_eq!(attack.current, None);

        for _ in 0..5 {
            attack.tick(hold(), hit(OTHER), GameMode::Survival, false, &mut world);
        }
        assert_eq!(world.take(), [Outgoing::Punch; 5]);

        attack.tick(hold(), hit(OTHER), GameMode::Survival, false, &mut world);
        assert_eq!(world.take(), [start(OTHER, 3), Outgoing::Punch]);
        assert_eq!(progress(&attack), Some((OTHER, 0.0)));
    }

    #[test]
    fn cbk_srv_001_switching_target_or_item_aborts_previous_and_starts_new() {
        let mut world = Fake::with(&[STONE, OTHER], false);
        world.rates.insert(STONE, 0.2);
        world.rates.insert(OTHER, 0.2);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        world.take();

        attack.tick(
            hold(),
            hit_face(OTHER, Direction::East),
            GameMode::Survival,
            false,
            &mut world,
        );
        assert_eq!(
            world.take(),
            [
                Outgoing::Abort {
                    pos: STONE,
                    face: Direction::East,
                },
                Outgoing::Start {
                    pos: OTHER,
                    face: Direction::East,
                    sequence: 2,
                },
                Outgoing::Punch,
            ]
        );

        world.hand = Some((Kind(1), Vec::new()));
        attack.tick(
            hold(),
            hit_face(OTHER, Direction::East),
            GameMode::Survival,
            false,
            &mut world,
        );
        assert_eq!(
            world.take(),
            [
                Outgoing::Abort {
                    pos: OTHER,
                    face: Direction::East,
                },
                Outgoing::Start {
                    pos: OTHER,
                    face: Direction::East,
                    sequence: 3,
                },
                Outgoing::Punch,
            ]
        );
    }

    #[test]
    fn cbk_srv_002_a_hold_on_the_block_of_an_ended_break_sends_a_new_start() {
        let mut world = Fake::with(&[STONE], true);
        world.rates.insert(STONE, 0.6);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        attack.tick(hold(), hit(STONE), GameMode::Survival, false, &mut world);
        assert_eq!(
            world.take(),
            [
                start(STONE, 1),
                Outgoing::Punch,
                Outgoing::Punch,
                finish(STONE, 2),
                Outgoing::Punch,
            ]
        );
        for _ in 0..5 {
            attack.tick(hold(), hit(STONE), GameMode::Survival, false, &mut world);
        }
        assert_eq!(world.take(), [Outgoing::Punch; 5]);
        attack.tick(hold(), hit(STONE), GameMode::Survival, false, &mut world);
        assert_eq!(world.take(), [start(STONE, 3), Outgoing::Punch]);

        attack.tick(hold(), None, GameMode::Survival, false, &mut world);
        attack.tick(hold(), hit(STONE), GameMode::Survival, false, &mut world);
        assert_eq!(
            world.take(),
            [abort(STONE), start(STONE, 4), Outgoing::Punch]
        );
    }

    #[test]
    fn cbk_srv_006_release_miss_and_screen_abort_active_break() {
        for cancel in [
            AttackInput::default(),
            AttackInput {
                screen_open: true,
                ..hold()
            },
        ] {
            let mut world = Fake::with(&[STONE], false);
            world.rates.insert(STONE, 0.2);
            let mut attack = Attack::default();
            attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
            world.take();
            attack.tick(cancel, hit(STONE), GameMode::Survival, false, &mut world);
            assert_eq!(
                world.take(),
                [Outgoing::Abort {
                    pos: STONE,
                    face: Direction::Down,
                }]
            );
            assert_eq!(attack.current, None);
        }

        let mut world = Fake::with(&[STONE], false);
        world.rates.insert(STONE, 0.2);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        world.take();
        attack.tick(hold(), None, GameMode::Survival, false, &mut world);
        assert_eq!(
            world.take(),
            [Outgoing::Abort {
                pos: STONE,
                face: Direction::Down,
            }]
        );
        assert_eq!(attack.current, None);
    }

    #[test]
    fn cbk_srv_003_zero_rate_never_finishes() {
        let mut world = Fake::with(&[STONE], false);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        for _ in 0..20 {
            attack.tick(hold(), hit(STONE), GameMode::Survival, false, &mut world);
        }
        assert!(world.solid.contains(&STONE));
        assert_eq!(progress(&attack), Some((STONE, 0.0)));
        assert!(
            !world
                .take()
                .iter()
                .any(|packet| matches!(packet, Outgoing::Finish { .. }))
        );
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
                "sprinting: {sprinting}, attack knockback: {attack_knockback}"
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
        attack.tick(screen, hit(STONE), GameMode::Creative, true, &mut world);
        attack.tick(press(), hit(STONE), GameMode::Creative, true, &mut world);
        attack.tick(hold(), hit(STONE), GameMode::Creative, true, &mut world);
        assert_eq!(world.take(), []);

        attack.tick(
            AttackInput::default(),
            hit(STONE),
            GameMode::Creative,
            true,
            &mut world,
        );
        attack.tick(press(), hit(STONE), GameMode::Creative, true, &mut world);
        assert_eq!(world.take(), [start(STONE, 1), Outgoing::Punch]);
    }

    #[test]
    fn cbk_inp_006_a_press_on_a_miss_keeps_the_break_until_the_cooldown_ends() {
        let mut world = Fake::with(&[STONE], false);
        world.rates.insert(STONE, 0.25);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        world.take();

        attack.tick(press(), None, GameMode::Survival, false, &mut world);
        for _ in 0..9 {
            attack.tick(hold(), None, GameMode::Survival, false, &mut world);
        }
        assert_eq!(world.take(), [Outgoing::Punch]);
        assert_eq!(progress(&attack), Some((STONE, 0.25)));

        attack.tick(hold(), None, GameMode::Survival, false, &mut world);
        assert_eq!(world.take(), [abort(STONE)]);
        assert_eq!(attack.current, None);
    }

    #[test]
    fn cbk_inp_006_an_item_in_use_or_a_piercing_weapon_postpones_the_stop_of_a_release() {
        for (using_item, piercing) in [(true, false), (false, true)] {
            let case = format!("using_item={using_item} piercing={piercing}");
            let mut world = Fake::with(&[STONE], false);
            world.rates.insert(STONE, 0.25);
            let mut attack = Attack::default();
            attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
            world.take();

            world.using_item = using_item;
            world.piercing = piercing;
            let released = AttackInput::default();
            attack.tick(released, hit(STONE), GameMode::Survival, false, &mut world);
            assert_eq!(world.take(), [], "{case}");
            assert_eq!(progress(&attack), Some((STONE, 0.25)), "{case}");

            world.using_item = false;
            world.piercing = false;
            attack.tick(released, hit(STONE), GameMode::Survival, false, &mut world);
            assert_eq!(world.take(), [abort(STONE)], "{case}");
            assert_eq!(attack.current, None, "{case}");
        }
    }

    #[test]
    fn cbk_srv_001_a_press_on_the_current_break_keeps_its_progress() {
        let mut world = Fake::with(&[STONE], false);
        world.rates.insert(STONE, 0.25);
        let mut attack = Attack::default();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        world.take();
        attack.tick(press(), hit(STONE), GameMode::Survival, false, &mut world);
        assert_eq!(world.take(), [Outgoing::Punch, Outgoing::Punch]);
        assert_eq!(progress(&attack), Some((STONE, 0.5)));
    }

    #[test]
    fn cbk_cre_006_an_attack_on_an_entity_sets_the_break_delay_with_the_creative_flag() {
        let pig = Some(Target::Entity(EntityHit {
            entity: Entity::PLACEHOLDER,
            point: DVec3::ZERO,
        }));
        for (creative, break_delay) in [(true, BREAK_DELAY), (false, 0)] {
            let mut attack = Attack::default();
            let mut world = Fake::default();
            attack.tick(press(), pig, GameMode::Survival, creative, &mut world);
            assert_eq!(attack.break_delay, break_delay, "creative flag: {creative}");
        }
    }
}
