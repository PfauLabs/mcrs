use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Populated, Query, Res};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_item_use::{
    ActiveUse, ItemCooldowns, ItemUseCancelled, ItemUseCommandsExt, ItemUseReleased,
    UseEntityRequest, UseItemCheck, UseItemClaim, UseItemRequest, UseItemState, UseStep,
};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_kind::kind::{Interaction, Pig};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_text::{IntoText, RawText, Text};

use crate::hologram_plugin::Hologram;

const COOLDOWN_TICKS: u32 = 20;
const STAGE_RADIUS: f64 = 3.0;
const LONGEST_DRAW_TICKS: u64 = 200;

/// Keeps the blocks around a hologram as they are. The check only refuses, so do nothing else here:
/// another plugin can refuse the same click for its own reason.
pub(crate) fn protect_the_stage(
    mut check: On<UseItemCheck>,
    holograms: Query<&Body, With<Hologram>>,
) {
    if let UseStep::Block(block) = check.request().step
        && holograms
            .iter()
            .any(|body| body.state().position.distance(block.pos.as_dvec3()) < STAGE_RADIUS)
    {
        check.event_mut().deny();
    }
}

/// Answers a click on the interaction and puts the held item on a cooldown.
pub(crate) fn answer_click(
    mut claim: On<UseItemClaim>,
    spots: Query<(), (With<Hologram>, With<Interaction>)>,
    mut players: Query<(&Owner, &mut ItemCooldowns)>,
    stacks: Stacks,
    clock: Res<BirthClock>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let click = *claim.request();
    let on_spot = matches!(click.step, UseStep::Entity(target) if spots.contains(target.entity));
    // Only the first plugin that claims a click gets `true`, so one click has one answer.
    // A key that stays down clicks again each 4 ticks. One answer is enough.
    if !on_spot || !claim.event_mut().claim() || click.held {
        return;
    }
    let Ok((owner, mut cooldowns)) = players.get_mut(click.entity) else {
        return;
    };
    if let Some(stack) = click.stack.and_then(|stack| stacks.view(stack)) {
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

/// Holds a bow that is drawn. The release below decides what the bow does.
///
/// The step of the item comes after the step of the block or the entity under the crosshair, and
/// only when nothing took that step. So a door opens, and a wall does not stop the bow.
pub(crate) fn draw_bow(mut claim: On<UseItemClaim>, stacks: Stacks, mut commands: Commands) {
    let click = *claim.request();
    let bow = click
        .stack
        .and_then(|stack| stacks.kind(stack))
        .is_some_and(|kind| kind.0 == Item::Bow.id().number());
    if !bow || click.step != UseStep::Item {
        return;
    }
    if claim.event_mut().claim() {
        commands.entity(click.entity).start_item_use(click.hand);
    } else {
        bevy_log::info!("another plugin uses the bow");
    }
}

pub(crate) fn release_bow(release: On<ItemUseReleased>) {
    bevy_log::info!("a bow is released after {} ticks", release.ticks);
}

/// A use has no end by time. This plugin lets the string go by itself.
pub(crate) fn tire(mut players: Populated<&mut ActiveUse>, clock: Res<BirthClock>) {
    for mut active in &mut players {
        let tired = active
            .get()
            .is_some_and(|item| clock.0.saturating_sub(item.start) >= LONGEST_DRAW_TICKS);
        // `finish` ends the use with no event. Call it only when there is something to end, so
        // that a player who holds nothing does not count as changed.
        if tired && let Some(item) = active.finish() {
            bevy_log::info!("the {:?} hand is tired", item.hand);
        }
    }
}

/// A swap, another slot, a death or a leave. The bow must not shoot.
pub(crate) fn cancel_bow(cancel: On<ItemUseCancelled>) {
    bevy_log::info!("a draw stops after {} ticks", cancel.ticks);
}

/// A behaviour that another plugin can stop or replace reads the request and acts on `Open`.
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
