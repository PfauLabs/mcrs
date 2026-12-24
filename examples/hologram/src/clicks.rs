use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Query, Res};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player::{
    ItemCooldowns, UseEntityRequest, UseItemCheck, UseItemRequest, UseItemState,
};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_kind::kind::{Interaction, Pig};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_text::{IntoText, RawText, Text};

use crate::hologram_plugin::Hologram;

const COOLDOWN_TICKS: u32 = 20;

type Clicker = (
    &'static Owner,
    Option<&'static Slots>,
    Option<&'static Selected>,
    &'static mut ItemCooldowns,
);

/// Answers a click on the interaction and puts the held item on a cooldown.
pub(crate) fn answer_click(
    mut check: On<UseItemCheck>,
    spots: Query<(), (With<Hologram>, With<Interaction>)>,
    mut players: Query<Clicker>,
    stacks: Stacks,
    clock: Res<BirthClock>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let click = *check.request();
    // A key that stays down clicks again each 4 ticks. One answer is enough.
    let on_spot = click
        .target
        .is_some_and(|target| spots.contains(target.entity));
    // Only the first plugin that claims a use gets `true`, so one click has one answer.
    if !on_spot || !check.event_mut().claim() || click.held {
        return;
    }
    let Ok((owner, slots, selected, mut cooldowns)) = players.get_mut(click.entity) else {
        return;
    };
    let held = match click.hand {
        Hand::Main => slots
            .and_then(|slots| slots.get(usize::from(selected.map_or(0, |selected| selected.0)))),
        Hand::Off => None,
    };
    if let Some(stack) = held.and_then(|stack| stacks.view(stack)) {
        cooldowns.start(&stack, clock.0, COOLDOWN_TICKS);
    }
    let answer: Text = "The hologram heard you".into_text();
    let Ok(content) = RawText::from_text(&answer) else {
        return;
    };
    packets.write(to(
        owner.0,
        PacketPayload::SystemChat(ClientboundSystemChatPacket {
            content,
            overlay: true,
        }),
    ));
}

/// A behaviour that another plugin can stop reads the request, not the check.
pub(crate) fn pet_statue(
    request: On<UseEntityRequest>,
    statues: Query<Entity, (With<Hologram>, With<Pig>)>,
) {
    if request.state() == UseItemState::Open && statues.contains(request.target.entity) {
        bevy_log::info!("a player pets the statue at {}", request.target.point);
    }
}

pub(crate) fn log_use(request: On<UseItemRequest>) {
    if let UseItemState::Refused(reason) = request.state() {
        bevy_log::info!("the use of an item is refused: {reason:?}");
    }
}
