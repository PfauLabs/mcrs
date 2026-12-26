use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, In, Query, Res, ResMut};
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_behaviour::{PlaceRequest, WriteId, WriteResult};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_block::{
    UseItemOnRequest, block_state, in_reach, reach, run_block_ingress,
};
use mcrs_minecraft_engine_block_update::{
    BlockPlaceRequest, BlockSetRequest, BlockWriteOutcome, WriteIds,
};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::{StackCommandsExt, Stacks};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_engine_player_state::{PlayerBody, ShiftKey};
use mcrs_minecraft_engine_player_swing::{SwingPlayer, SwingSource};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::Holds;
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

use crate::adventure_rules::{AdventureRules, Clicked};
use crate::pick_block::pick_block;
use mcrs_minecraft_player_holders::PlayerInventoryAction;

#[derive(Clone, Copy, Debug, Default)]
pub struct BlockPlacePlugin;

impl Plugin for BlockPlacePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SwingPlayer>()
            .add_message::<PlayerInventoryAction>()
            .add_message::<BlockWriteOutcome>()
            .add_message::<BlockPlaceRequest>()
            .init_resource::<WriteIds>()
            .add_observer(request_placement)
            .add_observer(pick_block);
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

#[derive(Clone, Copy)]
struct Requested {
    id: WriteId,
    spends: Option<Entity>,
    swing: SwingPlayer,
}

#[derive(Clone, Copy)]
struct Answer {
    session: PlayerSession,
    dimension: Entity,
    face: Direction,
    clicked: BlockPos,
    adjacent: BlockPos,
    heights: (i32, i32),
    void_air: BlockStateId,
    limit_message: bool,
    requested: Option<Requested>,
}

#[expect(
    clippy::too_many_lines,
    reason = "the checks of PLC-ORD-001 that read no block run in their order over one request"
)]
fn request_placement(
    used: On<UseItemOnRequest>,
    placers: Query<PlacerItem>,
    stacks: Stacks,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    items: Option<Res<Items>>,
    adventure: AdventureRules,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut places: MessageWriter<BlockPlaceRequest>,
    mut ids: ResMut<WriteIds>,
    mut commands: Commands,
) {
    let (Some(definitions), Some(items)) = (definitions, items) else {
        return;
    };
    let request = used.event();
    if request.sequence.0 < 0 {
        return;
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
        return;
    };
    let session = owner.0;
    let clicked = request.block_pos;
    let dimensions = body.dimensions();
    let eye = dimensions.eye(transform.translation);
    let limit = reach(body.attributes.map(Attributes::instances));
    if !limit.is_some_and(|limit| in_reach(eye, clicked, limit))
        || !cursor_in_range(request.cursor.to_array())
    {
        return;
    }
    let Some(view) = world.get(dimension.0) else {
        return;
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
        return;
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
            kind.0 == Item::FlintAndSteel.id().number() || kind.0 == Item::FireCharge.id().number()
        });
    let held = held_stack.and_then(|stack| {
        let item = block_item(&definitions, &items, &stacks, stack)?;
        Some((stack, item))
    });
    let holds_block = held.is_some();
    let teleporting = teleport.is_some_and(|teleport| teleport.pending().is_some());
    let placer = Placer {
        mode: mode.0,
        op_level: op_level.map_or(0, |level| level.clamped()),
    };
    let passes = |stack: Entity, block: Id<Block>| {
        let can_place_on = mode.0 != GameMode::Adventure
            || view.block(clicked).is_ok_and(|state| {
                adventure.allows(
                    &stacks,
                    stack,
                    &definitions,
                    Clicked {
                        dimension: dimension.0,
                        pos: clicked,
                        state,
                    },
                )
            });
        can_place_on && placer.allows(block)
    };
    let accepted = held.filter(|&(stack, ref item)| !teleporting && passes(stack, item.block));
    let requested = accepted.map(|(stack, item)| {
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
        Requested {
            id,
            spends: (mode.0 != GameMode::Creative).then_some(stack),
            swing: placement_swing(request.entity, request.hand, item.interact),
        }
    });
    let answer = Answer {
        session,
        dimension: dimension.0,
        face: request.face,
        clicked,
        adjacent,
        heights,
        void_air,
        limit_message: (holds_block || ignites) && at_limit(request.face, clicked.y, heights),
        requested,
    };
    commands.queue(move |world: &mut World| {
        if answer.requested.is_some() {
            run_block_ingress(world);
        }
        world.run_system_cached_with(answer_placement, answer)
    });
}

fn answer_placement(
    In(answer): In<Answer>,
    mut outcomes: MessageReader<BlockWriteOutcome>,
    world: WorldView,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut swings: MessageWriter<SwingPlayer>,
    mut commands: Commands,
) {
    let placed = answer.requested.filter(|requested| {
        outcomes.read().any(|outcome| {
            outcome.id == requested.id
                && matches!(outcome.result, WriteResult::Written { changed: true, .. })
        })
    });
    if let Some(placed) = placed {
        swings.write(placed.swing);
        if let Some(stack) = placed.spends {
            commands.entity(stack).consume(1);
        }
    } else if answer.limit_message {
        packets.write_batch(height_message(answer.session, answer.face, answer.heights));
    }
    let Some(view) = world.get(answer.dimension) else {
        return;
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
    interact: Option<SwingAnimation>,
}

fn placement_swing(player: Entity, hand: Hand, animation: Option<SwingAnimation>) -> SwingPlayer {
    let animation = animation.unwrap_or_default();
    let kind = match animation.kind {
        SwingKind::None => SwingAnimationKind::None,
        SwingKind::Whack => SwingAnimationKind::Whack,
        SwingKind::Stab => SwingAnimationKind::Stab,
    };
    SwingPlayer::new(
        player,
        SwingSource::Interaction,
        hand,
        kind,
        animation.duration.max(0),
    )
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
