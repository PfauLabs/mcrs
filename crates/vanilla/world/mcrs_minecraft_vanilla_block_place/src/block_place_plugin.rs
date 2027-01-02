use std::ops::RangeInclusive;

use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::{Commands, In, Query, Res};
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block::is_operator_block;
use mcrs_minecraft_block_behaviour::PlaceRequest;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_block::{
    BlockCommandsExt, BlockTurn, TurnResult, UseItemOnRequest, block_or_void, block_state,
    in_reach, reach,
};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_item::{StackCommandsExt, Stacks};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_engine_player_swing::{SwingPlayer, SwingSource};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_value::ShiftKey;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_simulation::PlaceWrite;
use mcrs_minecraft_swing::SwingAnimation;
use mcrs_minecraft_text::{Color, Style, Text, TranslateArg};
use mcrs_minecraft_vanilla_swing::InteractAnimation;
use mcrs_minecraft_volume::{BlockVolume, Volume};
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::adventure_rules::{AdventureRules, Clicked};
use crate::pick_block::pick_block;
use mcrs_minecraft_player_holders::PlayerInventoryAction;

#[derive(Clone, Copy, Debug, Default)]
pub struct BlockPlacePlugin;

impl Plugin for BlockPlacePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlayerInventoryAction>()
            .add_observer(request_placement)
            .add_observer(pick_block);
    }
}

const OPERATOR_LEVEL: u8 = 2;
const LOWEST_CURSOR: f32 = -0.5;
const HIGHEST_CURSOR: f32 = 1.5;

#[derive(QueryData)]
struct Placer {
    owner: &'static Owner,
    uuid: &'static EntityUuid,
    mode: &'static PlayerGameMode,
    shape: PlayerShape,
    dimension: &'static InDimension,
    transform: &'static Transform,
    shift: Option<&'static ShiftKey>,
    op_level: Option<&'static PlayerOpLevel>,
    teleport: Option<&'static TeleportSync>,
    slots: Option<&'static Slots>,
    selected: Option<&'static Selected>,
}

impl PlacerItem<'_, '_> {
    fn reaches(&self, pos: BlockPos) -> bool {
        let eye = self.shape.dimensions().eye(self.transform.translation);
        reach(self.shape.attributes.map(Attributes::instances))
            .is_some_and(|limit| in_reach(eye, pos, limit))
    }

    fn held(&self, hand: Hand) -> Option<Entity> {
        let slot = match hand {
            Hand::Main => u16::from(self.selected?.0),
            Hand::Off => OFF_HAND,
        };
        self.slots?.get(usize::from(slot))
    }

    fn is_teleporting(&self) -> bool {
        self.teleport
            .is_some_and(|teleport| teleport.pending().is_some())
    }

    fn allows(&self, block: Id<Block>) -> bool {
        match self.mode.0 {
            GameMode::Spectator => false,
            GameMode::Creative => {
                !is_operator_block(block)
                    || self
                        .op_level
                        .is_some_and(|level| level.clamped() >= OPERATOR_LEVEL)
            }
            GameMode::Survival | GameMode::Adventure => !is_operator_block(block),
        }
    }
}

#[derive(Clone, Copy)]
struct Requested {
    dimension: Entity,
    spends: Option<Entity>,
    swing: SwingPlayer,
    refresh: Refresh,
}

fn request_placement(
    used: On<UseItemOnRequest>,
    placers: Query<Placer>,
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
    let Ok(placer) = placers.get(request.entity) else {
        return;
    };
    let session = placer.owner.0;
    let clicked = request.block_pos;
    if !placer.reaches(clicked) || !cursor_in_range(request.cursor.to_array()) {
        return;
    }
    let Some(view) = world.get(placer.dimension.0) else {
        return;
    };
    let heights = view.block_ys();
    if !heights.contains(&clicked.y) {
        let side = if clicked.y > *heights.end() {
            Direction::Up
        } else {
            Direction::Down
        };
        packets.write(height_message(session, side, &heights));
        return;
    }
    let held_stack = placer.held(request.hand);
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
    let can_place_on = |stack: Entity| {
        placer.mode.0 != GameMode::Adventure
            || view.block(clicked).is_ok_and(|state| {
                adventure.allows(
                    &stacks,
                    stack,
                    &definitions,
                    Clicked {
                        dimension: placer.dimension.0,
                        pos: clicked,
                        state,
                    },
                )
            })
    };
    let accepted = held.filter(|&(stack, ref item)| {
        !placer.is_teleporting() && can_place_on(stack) && placer.allows(item.block)
    });
    let refresh = Refresh {
        session,
        face: request.face,
        clicked,
        limit_message: (holds_block || ignites) && at_limit(request.face, clicked.y, &heights),
    };
    let Some((stack, item)) = accepted else {
        refresh.refuse(&view, &mut packets);
        refresh.send(&view, &definitions, &mut packets);
        return;
    };
    let requested = Requested {
        dimension: placer.dimension.0,
        spends: (placer.mode.0 != GameMode::Creative).then_some(stack),
        swing: SwingPlayer::animated(
            request.entity,
            SwingSource::Interaction,
            request.hand,
            item.interact.unwrap_or_default(),
        ),
        refresh,
    };
    let place = PlaceWrite {
        request: PlaceRequest {
            clicked,
            face: request.face,
            cursor: request.cursor.to_array(),
            yaw: placer.transform.rotation.yaw(),
            pitch: placer.transform.rotation.pitch(),
            sneaking: placer.shift.is_some_and(|shift| shift.0),
            held: item.state,
        },
        placer: *placer.uuid,
        bounds: placer.shape.bounds(placer.transform.translation),
    };
    commands.apply_blocks_then(BlockTurn::Place(place), answer_placement, requested);
}

fn answer_placement(
    In((result, requested)): In<(TurnResult, Requested)>,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut commands: Commands,
) {
    let placed = result.is_ok_and(|report| report.changed > 0);
    if placed {
        commands.trigger(requested.swing);
        if let Some(stack) = requested.spends {
            commands.entity(stack).consume(1);
        }
    }
    let refresh = requested.refresh;
    if let (Some(view), Some(definitions)) = (world.get(requested.dimension), definitions) {
        if !placed {
            refresh.refuse(&view, &mut packets);
        }
        refresh.send(&view, &definitions, &mut packets);
    }
}

#[derive(Clone, Copy)]
struct Refresh {
    session: PlayerSession,
    face: Direction,
    clicked: BlockPos,
    limit_message: bool,
}

impl Refresh {
    fn refuse(self, view: &impl Volume, packets: &mut MessageWriter<OutboundPlayerPacket>) {
        if self.limit_message {
            packets.write(height_message(self.session, self.face, &view.block_ys()));
        }
    }

    fn send(
        self,
        view: &impl BlockVolume,
        definitions: &BlockDefinitions,
        packets: &mut MessageWriter<OutboundPlayerPacket>,
    ) {
        for pos in [self.clicked, self.clicked + self.face.normal()] {
            if let Ok(state) = block_or_void(view, definitions, pos) {
                packets.write(to(self.session, block_state(pos, state)));
            }
        }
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
) -> OutboundPlayerPacket {
    let (key, limit) = if side == Direction::Up {
        ("build.tooHigh", *heights.end())
    } else {
        ("build.tooLow", *heights.start())
    };
    let text: Text = Text::translate_args(key, vec![TranslateArg::Number(Tag::Int(limit))])
        .styled(Style::new().color(Color::RED));
    to(
        session,
        PacketPayload::SystemChat {
            content: text,
            overlay: true,
        },
    )
}
