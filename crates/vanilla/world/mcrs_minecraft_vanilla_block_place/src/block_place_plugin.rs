use std::ops::RangeInclusive;

use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, In, Query, Res};
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_behaviour::PlaceRequest;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_block::{
    BlockCommandsExt, BlockTurn, TurnReport, UseItemOnRequest, block_state, in_reach, reach,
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
use mcrs_minecraft_simulation::PlaceWrite;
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
    spends: Option<Entity>,
    swing: SwingPlayer,
}

#[derive(Clone, Copy)]
struct Answer {
    session: PlayerSession,
    dimension: Entity,
    face: Direction,
    clicked: BlockPos,
    limit_message: bool,
    requested: Option<Requested>,
}

#[expect(
    clippy::too_many_lines,
    reason = "the checks of PLC-ORD-001 that need no target run in their order over one request"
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
    let heights = build_heights(&view);
    if !heights.contains(&clicked.y) {
        let side = if clicked.y > *heights.end() {
            Direction::Up
        } else {
            Direction::Down
        };
        packets.write_batch(height_message(session, side, &heights));
        return;
    }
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
    let mut answer = Answer {
        session,
        dimension: dimension.0,
        face: request.face,
        clicked,
        limit_message: (holds_block || ignites) && at_limit(request.face, clicked.y, &heights),
        requested: None,
    };
    let Some((stack, item)) = accepted else {
        commands.run_system_cached_with(answer_placement, (TurnReport::default(), answer));
        return;
    };
    answer.requested = Some(Requested {
        spends: (mode.0 != GameMode::Creative).then_some(stack),
        swing: placement_swing(request.entity, request.hand, item.interact),
    });
    let place = PlaceWrite {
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
        bounds: body.bounds(transform.translation),
    };
    commands.apply_blocks_then(BlockTurn::Place(place), answer_placement, answer);
}

fn answer_placement(
    In((report, answer)): In<(TurnReport, Answer)>,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut swings: MessageWriter<SwingPlayer>,
    mut commands: Commands,
) {
    let view = world.get(answer.dimension);
    if let Some(placed) = answer.requested.filter(|_| report.changed > 0) {
        swings.write(placed.swing);
        if let Some(stack) = placed.spends {
            commands.entity(stack).consume(1);
        }
    } else if let Some(view) = view.as_ref().filter(|_| answer.limit_message) {
        let heights = build_heights(view);
        packets.write_batch(height_message(answer.session, answer.face, &heights));
    }
    let (Some(view), Some(definitions)) = (view, definitions) else {
        return;
    };
    for pos in [answer.clicked, answer.clicked + answer.face.normal()] {
        let state = match view.block(pos) {
            Err(Unavailable::Outside) => Ok(definitions.default_state_of(Block::VoidAir.id())),
            other => other,
        };
        if let Ok(state) = state {
            packets.write(to(answer.session, block_state(pos, state)));
        }
    }
}

fn build_heights(view: &impl Volume) -> RangeInclusive<i32> {
    let bounds = view.bounds();
    bounds.min.y..=bounds.max.y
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

fn at_limit(face: Direction, y: i32, heights: &RangeInclusive<i32>) -> bool {
    match face {
        Direction::Up => y >= *heights.end(),
        Direction::Down => y <= *heights.start(),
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
    heights: &RangeInclusive<i32>,
) -> Option<OutboundPlayerPacket> {
    let (key, limit) = if side == Direction::Up {
        ("build.tooHigh", *heights.end())
    } else {
        ("build.tooLow", *heights.start())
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
