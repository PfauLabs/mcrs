use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Query, Res};
use mcrs_minecraft_block::definition::{BlockEntry, Blocks, CycleStep};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_engine_block::{BlockWrites, UseItemOnRequest, UseItemOnState};
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::ShiftKey;
use mcrs_minecraft_engine_player_swing::SwingPlayer;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::{
    Entries, EntryKey, EntryRef, Holds, Leaf, Typed, ValueRef, ValueView,
};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::{IntoText, RawText, Text};
use mcrs_minecraft_vanilla_swing::InteractAnimation;

use crate::held_use::{OPERATOR_LEVEL, interact_swing, used_slot};

#[derive(Clone, Copy, Debug, Default)]
pub struct DebugStickPlugin;

impl Plugin for DebugStickPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SwingPlayer>()
            .add_observer(use_debug_stick);
    }
}

type UserItem<'a> = (
    &'a Owner,
    &'a PlayerGameMode,
    &'a InDimension,
    &'a Slots,
    Option<&'a Selected>,
    Option<&'a ShiftKey>,
    Option<&'a PlayerOpLevel>,
);

fn use_debug_stick(
    requested: On<UseItemOnRequest>,
    users: Query<UserItem>,
    stacks: Stacks,
    world: WorldView,
    blocks: Option<Res<Blocks>>,
    mut writes: BlockWrites,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut swings: MessageWriter<SwingPlayer>,
) {
    let Some(blocks) = blocks else {
        return;
    };
    let request = requested.event();
    if request.state() != UseItemOnState::Open {
        return;
    }
    let Ok((&Owner(session), mode, dimension, slots, selected, shift, op_level)) =
        users.get(request.entity)
    else {
        return;
    };
    let Some(stick) = used_slot(request.hand, selected)
        .and_then(|slot| slots.get(usize::from(slot)))
        .filter(|&stack| {
            stacks
                .kind(stack)
                .is_some_and(|kind| kind.0 == Item::DebugStick.id().number())
        })
        .and_then(|stack| stacks.view(stack))
    else {
        return;
    };
    let level = op_level.map_or(0, |level| level.clamped());
    if mode.0 != GameMode::Creative || level < OPERATOR_LEVEL {
        return;
    }
    let clicked = request.block_pos;
    let Some((state, id, block)) = world
        .get(dimension.0)
        .and_then(|view| writes.block(&view, clicked).ok())
        .and_then(|state| Some((state, blocks.block_index(state)?, blocks.owner(state)?)))
    else {
        return;
    };
    if block.properties.0.is_empty() {
        packets.write_batch(overlay(
            session,
            "empty",
            vec![Text::text(block.identifier.as_str().to_owned())],
        ));
        return;
    }
    let selection: Option<Selection> = stick.get();
    let Some(selection) = selection else {
        return;
    };
    let step = if shift.is_some_and(|shift| shift.0) {
        CycleStep::Previous
    } else {
        CycleStep::Next
    };
    let Some((property, new_state, value)) = cycled_property(block, selection.property_of(id))
        .and_then(|property| {
            let new_state = block.cycled(state, property, step)?;
            Some((property, new_state, block.value_of(new_state, property)?))
        })
    else {
        return;
    };
    writes.write(BlockSetRequest::replace_keeping_shape(
        dimension.0,
        clicked,
        state,
        new_state,
    ));
    packets.write_batch(overlay(
        session,
        "update",
        vec![Text::text(property.to_owned()), Text::text(value.to_text())],
    ));
    let animation: Option<InteractAnimation> = stick.get();
    swings.write(interact_swing(
        request.entity,
        request.hand,
        animation.map(|animation| animation.0),
    ));
}

struct Selection<'a>(Entries<'a>);

impl<'a> Typed<'a> for Selection<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::DebugStickState.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        match ValueView::of(value) {
            Ok(ValueView::Entries(entries)) => Some(Self(entries)),
            _ => None,
        }
    }
}

impl<'a> Selection<'a> {
    fn property_of(self, block: Id<Block>) -> Option<&'a str> {
        self.0
            .map_while(Result::ok)
            .filter_map(|(key, value)| {
                let EntryKey::Value(key) = key else {
                    return None;
                };
                match (ValueView::of(key), ValueView::of(value)) {
                    (
                        Ok(ValueView::Entry(EntryRef::Id(id))),
                        Ok(ValueView::Leaf(Leaf::String(property))),
                    ) if usize::try_from(id).ok()? == block.index() => Some(property),
                    _ => None,
                }
            })
            .last()
    }
}

fn cycled_property<'a>(block: &'a BlockEntry, selected: Option<&str>) -> Option<&'a str> {
    let properties = &block.properties.0;
    properties
        .iter()
        .find(|property| Some(&*property.name) == selected)
        .or_else(|| properties.iter().min_by(|a, b| a.name.cmp(&b.name)))
        .map(|property| &*property.name)
}

fn overlay(
    session: PlayerSession,
    message: &str,
    arguments: Vec<Text>,
) -> Option<OutboundPlayerPacket> {
    let text = Text::translate(format!("item.minecraft.debug_stick.{message}"), arguments);
    let content = RawText::from_text(&text.into_text()).ok()?;
    Some(to(
        session,
        PacketPayload::SystemChat(ClientboundSystemChatPacket {
            content,
            overlay: true,
        }),
    ))
}
