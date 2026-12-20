use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut, SystemParam};
use bevy_ecs::world::EntityWorldMut;
use bevy_math::DVec3;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_behaviour::{PlaceRequest, WriteId, WriteResult};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_block::{
    BlockBreakSet, BlockSimulationSet, PendingBlocks, UseItemOnRequest, block_state, eye_position,
    in_reach, reach,
};
use mcrs_minecraft_engine_block_update::{
    BlockPlaceRequest, BlockSetRequest, BlockWriteOutcome, WriteAnswerSet, WriteIds,
};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::{
    HolderCommandsExt, StackCommandsExt, Stacks, capacity, spawn_stack,
};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_engine_player_state::{PlayerBody, ShiftKey};
use mcrs_minecraft_engine_player_swing::SwingPlayer;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::{Count, ItemStack};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_swing::{SwingAnimation, SwingKind};
use mcrs_minecraft_text::{Color, IntoText, RawText, Text, TranslateArg};
use mcrs_minecraft_vanilla_swing::InteractAnimation;
use mcrs_minecraft_volume::{BlockVolume, Unavailable, Volume};
use mcrs_voxel::{BlockPos, BlockStateId};
use rustc_hash::FxHashMap;

use crate::adventure_rules::{AdventureRules, Clicked};
use crate::pick_block::pick_blocks;
use mcrs_minecraft_player_holders::{PickBlockRequest, PlayerInventoryAction};

#[derive(Clone, Copy, Debug, Default)]
pub struct BlockPlacePlugin;

impl Plugin for BlockPlacePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SwingPlayer>()
            .add_message::<PickBlockRequest>()
            .add_message::<PlayerInventoryAction>()
            .add_message::<BlockWriteOutcome>()
            .add_message::<BlockPlaceRequest>()
            .init_resource::<WriteIds>()
            .init_resource::<PlaceAnswers>()
            .add_systems(
                FixedUpdate,
                (
                    request_placements
                        .run_if(on_message::<UseItemOnRequest>)
                        .in_set(TickSet::ClientInput)
                        .after(BlockBreakSet),
                    answer_placements
                        .run_if(answers_pending)
                        .in_set(TickSet::WorldWrite)
                        .in_set(WriteAnswerSet::Placement)
                        .after(BlockSimulationSet)
                        .before(DamageSet::Collect),
                    pick_blocks
                        .run_if(on_message::<PickBlockRequest>)
                        .in_set(TickSet::ClientInput)
                        .after(BlockBreakSet),
                ),
            );
    }
}

const OPERATOR_BLOCKS: [Block; 7] = [
    Block::CommandBlock,
    Block::ChainCommandBlock,
    Block::RepeatingCommandBlock,
    Block::StructureBlock,
    Block::Jigsaw,
    Block::TestBlock,
    Block::TestInstanceBlock,
];
const OPERATOR_LEVEL: u8 = 2;
const LOWEST_CURSOR: f32 = -0.5;
const HIGHEST_CURSOR: f32 = 1.5;

type PlacerItem<'a> = (
    &'a Owner,
    &'a EntityUuid,
    &'a PlayerGameMode,
    PlayerBody,
    &'a InDimension,
    &'a Transform,
    Option<&'a ShiftKey>,
    Option<&'a PlayerOpLevel>,
    Option<&'a TeleportSync>,
    Option<&'a Slots>,
    Option<&'a Selected>,
);

struct Taken {
    id: WriteId,
    player: Entity,
    slot: u16,
    stack: Entity,
    item: Option<ItemStack>,
    room: u8,
    at: DVec3,
    swing: SwingPlayer,
}

struct Answer {
    session: PlayerSession,
    dimension: Entity,
    face: Direction,
    clicked: BlockPos,
    adjacent: BlockPos,
    heights: (i32, i32),
    void_air: BlockStateId,
    limit_message: bool,
    taken: Option<Taken>,
    result: Option<WriteResult>,
}

#[derive(Resource, Default)]
struct PlaceAnswers(Vec<Answer>);

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn answers_pending(answers: Res<PlaceAnswers>) -> bool {
    !answers.0.is_empty()
}

#[expect(
    clippy::too_many_lines,
    reason = "the checks of PLC-ORD-001 that read no block run in their order over one request"
)]
fn request_placements(
    mut requests: MessageReader<UseItemOnRequest>,
    placers: Query<PlacerItem>,
    mut stacks: Stacks,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    items: Option<Res<Items>>,
    adventure: AdventureRules,
    writes: PendingBlocks,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut places: MessageWriter<BlockPlaceRequest>,
    mut ids: ResMut<WriteIds>,
    mut answers: ResMut<PlaceAnswers>,
    mut spent: Local<FxHashMap<Entity, u8>>,
    mut commands: Commands,
) {
    let (Some(definitions), Some(items)) = (definitions, items) else {
        requests.clear();
        return;
    };
    spent.clear();
    for request in requests.read() {
        if request.sequence.0 < 0 {
            continue;
        }
        let Ok((
            owner,
            uuid,
            mode,
            body,
            dimension,
            transform,
            shift,
            op_level,
            teleport,
            slots,
            selected,
        )) = placers.get(request.entity)
        else {
            continue;
        };
        let session = owner.0;
        let clicked = request.block_pos;
        let dimensions = body.dimensions();
        let eye = eye_position(transform.translation, dimensions);
        let limit = reach(body.attributes.map(Attributes::instances));
        if !limit.is_some_and(|limit| in_reach(eye, clicked, limit))
            || !cursor_in_range(request.cursor.to_array())
        {
            continue;
        }
        let Some(view) = world.get(dimension.0) else {
            continue;
        };
        let bounds = view.bounds();
        let heights = (bounds.min.y, bounds.max.y);
        if !(heights.0..=heights.1).contains(&clicked.y) {
            let side = if clicked.y > heights.1 {
                Direction::Up
            } else {
                Direction::Down
            };
            packets.write_batch(height_message(session, side, heights));
            continue;
        }
        let void_air = definitions.default_state_of(Block::VoidAir.id());
        let adjacent = clicked + request.face.normal();
        let slot = match request.hand {
            Hand::Main => selected.map(|selected| u16::from(selected.0)),
            Hand::Off => Some(OFF_HAND),
        };
        let held_stack = slot.and_then(|slot| slots?.get(usize::from(slot)));
        let ignites = held_stack
            .and_then(|stack| stacks.kind(stack))
            .is_some_and(|kind| {
                kind.0 == Item::FlintAndSteel.id().number()
                    || kind.0 == Item::FireCharge.id().number()
            });
        let held = held_stack.and_then(|stack| {
            let item = block_item(&definitions, &items, &stacks, stack)?;
            (spent.get(&stack).copied().unwrap_or(0) < item.count).then_some((stack, item))
        });
        let holds_block = held.is_some();
        let teleporting = teleport.is_some_and(|teleport| teleport.pending().is_some());
        let placer = Placer {
            mode: mode.0,
            op_level: op_level.map_or(0, |level| level.clamped()),
        };
        let passes = |stack: Entity, block: Id<Block>| {
            let can_place_on = mode.0 != GameMode::Adventure
                || writes.block(&view, clicked).is_ok_and(|state| {
                    adventure.allows(
                        &stacks,
                        stack,
                        &definitions,
                        Clicked {
                            dimension: dimension.0,
                            pos: clicked,
                            state,
                            entity_current: !writes.is_pending(clicked),
                        },
                    )
                });
            can_place_on && placer.allows(block)
        };
        let accepted = held
            .filter(|&(stack, ref item)| !teleporting && passes(stack, item.block))
            .zip(slot);
        let taken = accepted.map(|((stack, item), slot)| {
            let consumes = mode.0 != GameMode::Creative;
            let returned = consumes.then(|| one_of(&mut stacks, stack)).flatten();
            if consumes {
                let count = spent.entry(stack).or_default();
                *count = count.saturating_add(1);
                commands.entity(stack).consume(1);
            }
            let id = ids.allocate();
            places.write(BlockPlaceRequest {
                id,
                dimension: dimension.0,
                request: PlaceRequest {
                    clicked,
                    face: request.face,
                    cursor: request.cursor.to_array(),
                    yaw: transform.rotation.yaw(),
                    pitch: transform.rotation.pitch(),
                    sneaking: shift.is_some_and(|shift| shift.0),
                    held: item.state,
                },
                placer: *uuid,
                bounds: Aabb::of_body(transform.translation, dimensions.width, dimensions.height),
                recursion_left: BlockSetRequest::RECURSION_LIMIT,
            });
            Taken {
                id,
                player: request.entity,
                slot,
                stack,
                item: returned,
                room: capacity(&stacks, stack),
                at: transform.translation,
                swing: placement_swing(request.entity, request.hand, item.interact),
            }
        });
        answers.0.push(Answer {
            session,
            dimension: dimension.0,
            face: request.face,
            clicked,
            adjacent,
            heights,
            void_air,
            limit_message: (holds_block || ignites) && at_limit(request.face, clicked.y, heights),
            taken,
            result: None,
        });
    }
}

fn one_of(stacks: &mut Stacks, stack: Entity) -> Option<ItemStack> {
    let mut value = stacks.to_value(stack)?;
    value.set_count(Count::new(1)?);
    Some(value)
}

fn answer_placements(
    mut outcomes: MessageReader<BlockWriteOutcome>,
    mut answers: ResMut<PlaceAnswers>,
    world: WorldView,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut swings: MessageWriter<SwingPlayer>,
    mut waiting: Local<FxHashMap<WriteId, usize>>,
    mut hands: Hands,
) {
    waiting.clear();
    for (index, answer) in answers.0.iter().enumerate() {
        if let Some(taken) = &answer.taken {
            waiting.insert(taken.id, index);
        }
    }
    for outcome in outcomes.read() {
        let Some(&index) = waiting.get(&outcome.id) else {
            continue;
        };
        if let Some(answer) = answers.0.get_mut(index)
            && answer.dimension == outcome.dimension
        {
            answer.result = Some(outcome.result);
        }
    }
    for answer in answers.0.drain(..) {
        let placed = matches!(
            answer.result,
            Some(WriteResult::Written { changed: true, .. })
        );
        match answer.taken {
            Some(taken) if placed => {
                swings.write(taken.swing);
            }
            taken => {
                if let Some(taken) = taken {
                    hands.give_back(taken);
                }
                if answer.limit_message {
                    packets.write_batch(height_message(
                        answer.session,
                        answer.face,
                        answer.heights,
                    ));
                }
            }
        }
        let Some(view) = world.get(answer.dimension) else {
            continue;
        };
        for pos in [answer.clicked, answer.adjacent] {
            let state = match view.block(pos) {
                Err(Unavailable::Outside) => Ok(answer.void_air),
                other => other,
            };
            if let Ok(state) = state {
                packets.write(to(answer.session, block_state(pos, state)));
            }
        }
    }
    hands.spawn_returned();
}

#[derive(SystemParam)]
struct Hands<'w, 's> {
    holders: Query<'w, 's, &'static Slots>,
    stacks: Stacks<'w, 's>,
    returned: Local<'s, FxHashMap<Entity, u8>>,
    spawned: Local<'s, Vec<Returned>>,
    commands: Commands<'w, 's>,
}

struct Returned {
    player: Entity,
    slot: u16,
    item: ItemStack,
    room: u8,
}

impl Hands<'_, '_> {
    fn give_back(&mut self, taken: Taken) {
        let Some(item) = taken.item else {
            return;
        };
        let hand = self
            .holders
            .get(taken.player)
            .ok()
            .map(|slots| slots.get(usize::from(taken.slot)));
        match hand {
            Some(None) => {
                let waiting = self
                    .spawned
                    .iter_mut()
                    .find(|held| held.player == taken.player && held.slot == taken.slot);
                match waiting {
                    None => self.spawned.push(Returned {
                        player: taken.player,
                        slot: taken.slot,
                        item,
                        room: taken.room,
                    }),
                    Some(held) => {
                        let next = (held.item.same_item(&item) && held.item.same_components(&item))
                            .then(|| held.item.count().get().checked_add(1))
                            .flatten()
                            .filter(|&next| next <= held.room)
                            .and_then(Count::new);
                        match next {
                            Some(next) => held.item.set_count(next),
                            None => {
                                self.commands
                                    .entity(taken.player)
                                    .give_or_drop(item, taken.at);
                            }
                        }
                    }
                }
            }
            Some(Some(stack)) if stack == taken.stack => {
                let back = self.returned.get(&stack).copied().unwrap_or(0);
                let next = self
                    .stacks
                    .count(stack)
                    .and_then(|count| count.get().checked_add(back)?.checked_add(1))
                    .filter(|&next| next <= capacity(&self.stacks, stack))
                    .and_then(Count::new);
                match next {
                    Some(next) => {
                        self.returned.insert(stack, back.saturating_add(1));
                        self.commands.entity(stack).insert(next).touch();
                    }
                    None => {
                        self.commands
                            .entity(taken.player)
                            .give_or_drop(item, taken.at);
                    }
                }
            }
            _ => {
                self.commands
                    .entity(taken.player)
                    .give_or_drop(item, taken.at);
            }
        }
    }

    fn spawn_returned(&mut self) {
        for held in self.spawned.drain(..) {
            let stack = self.commands.spawn_empty().id();
            self.commands
                .entity(stack)
                .queue(move |entity: EntityWorldMut| spawn_stack(entity, held.item))
                .put_at(held.player, held.slot);
        }
        self.returned.clear();
    }
}

struct Placer {
    mode: GameMode,
    op_level: u8,
}

impl Placer {
    fn allows(&self, block: Id<Block>) -> bool {
        if self.mode == GameMode::Spectator {
            return false;
        }
        let operator_block = OPERATOR_BLOCKS
            .iter()
            .any(|operator| operator.id() == block);
        !operator_block || (self.mode == GameMode::Creative && self.op_level >= OPERATOR_LEVEL)
    }
}

fn at_limit(face: Direction, y: i32, (lowest, highest): (i32, i32)) -> bool {
    match face {
        Direction::Up => y >= highest,
        Direction::Down => y <= lowest,
        _ => false,
    }
}

fn cursor_in_range(cursor: [f32; 3]) -> bool {
    cursor
        .iter()
        .all(|value| (LOWEST_CURSOR..=HIGHEST_CURSOR).contains(value))
}

struct BlockItem {
    block: Id<Block>,
    state: BlockStateId,
    count: u8,
    interact: Option<SwingAnimation>,
}

fn placement_swing(player: Entity, hand: Hand, animation: Option<SwingAnimation>) -> SwingPlayer {
    let animation = animation.unwrap_or_default();
    let kind = match animation.kind {
        SwingKind::None => SwingAnimationKind::None,
        SwingKind::Whack => SwingAnimationKind::Whack,
        SwingKind::Stab => SwingAnimationKind::Stab,
    };
    SwingPlayer::new(player, hand, kind, animation.duration.max(0))
}

fn block_item(
    definitions: &BlockDefinitions,
    items: &Items,
    stacks: &Stacks,
    stack: Entity,
) -> Option<BlockItem> {
    let view = stacks.view(stack)?;
    let state = items
        .get(Id::checked(stacks.kind(stack)?.0, items.len())?)?
        .block_placer?;
    let interact: Option<InteractAnimation> = view.get();
    Some(BlockItem {
        block: definitions.block_index(state)?,
        state,
        count: stacks.count(stack)?.get(),
        interact: interact.map(|animation| animation.0),
    })
}

fn height_message(
    session: PlayerSession,
    side: Direction,
    (lowest, highest): (i32, i32),
) -> Option<OutboundPlayerPacket> {
    let (key, limit) = if side == Direction::Up {
        ("build.tooHigh", highest)
    } else {
        ("build.tooLow", lowest)
    };
    let text: Text =
        Text::translate_args(key, vec![TranslateArg::Number(NbtTag::Int(limit))]).color(Color::RED);
    let content = RawText::from_text(&text).ok()?;
    Some(to(
        session,
        PacketPayload::SystemChat(ClientboundSystemChatPacket {
            content,
            overlay: true,
        }),
    ))
}
