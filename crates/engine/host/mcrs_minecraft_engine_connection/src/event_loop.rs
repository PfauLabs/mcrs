use crate::pre_game_pass::PassMoment;
use crate::{InboundPacketRate, InboundRateLimit, ServerSideConnection};
use crate::{PRE_GAME_FRAMES_PER_TICK, PreGame, TickWake};
use bevy_ecs::change_detection::ResMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Commands;
use bevy_ecs::system::{Populated, Res};
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_protocol::ConnectionState;

const CONNECTIONS_PER_PASS: usize = 16;

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "network::process_received_packet", skip_all)
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the sites build the disconnect text of a malformed packet, so a tick allocates only when a peer sends one and then drops its connection"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(19))]
pub fn run_event_loop(
    mut query: Populated<(
        Entity,
        &mut ServerSideConnection,
        &mut InboundPacketRate,
        &mut PreGame,
        &ConnectionState,
    )>,
    rate_limit: Option<Res<InboundRateLimit>>,
    moment: Option<Res<PassMoment>>,
    wake: Option<Res<TickWake>>,
    mut commands: Commands,
    mut dispatcher: ResMut<PacketDispatcher>,
) {
    let rate_limit = rate_limit.as_deref().copied().unwrap_or_default();
    let moment = moment.as_deref().copied().unwrap_or_default();
    let mut served = 0;
    let mut unfinished = false;
    for (entity, mut conn, mut rate, mut pre_game, &state) in &mut query {
        if state == ConnectionState::Game {
            commands.entity(entity).try_remove::<PreGame>();
            continue;
        }
        match moment {
            PassMoment::InTick => pre_game.frames_left = PRE_GAME_FRAMES_PER_TICK,
            PassMoment::BetweenTicks if served == CONNECTIONS_PER_PASS => {
                unfinished = true;
                break;
            }
            PassMoment::BetweenTicks => {}
        }
        let frames = pre_game.frames_left;
        while pre_game.frames_left > 0 {
            let Some(pkt) = conn.receive(commands.entity(entity), &mut rate, rate_limit) else {
                break;
            };
            pre_game.frames_left -= 1;
            match dispatcher.dispatch_for(conn.raw.profile(), state, pkt.id, &pkt.payload) {
                Ok(Some(trigger)) => {
                    trigger.raise(commands.reborrow(), entity, pkt.payload);
                }
                Ok(None) => {}
                Err(malformed) => {
                    conn.reject(commands.entity(entity), &malformed);
                    break;
                }
            }
            if dispatcher.ends_state(state, pkt.id) {
                unfinished = true;
                break;
            }
        }
        if pre_game.frames_left < frames {
            served += 1;
        }
    }
    if unfinished && let Some(wake) = wake {
        wake.wake_pre_game();
    }
}
