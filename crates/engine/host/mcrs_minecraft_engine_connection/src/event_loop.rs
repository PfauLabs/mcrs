use crate::{BridgeTelemetry, InboundPacketRate, InboundRateLimit, ServerSideConnection};
use bevy_ecs::change_detection::ResMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::Commands;
use bevy_ecs::system::{Populated, Res};
use mcrs_minecraft_engine_packet_events::PacketDispatcher;
use mcrs_minecraft_network::ConnectionState;
use tracing::warn;

pub const PRE_GAME_FRAMES_PER_PASS: usize = 16;

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "network::process_received_packet", skip_all)
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the hand-off stamp measures wall-clock time for the stalled-writer check, which must not depend on the game clock"
    )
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
        &ConnectionState,
    )>,
    rate_limit: Option<Res<InboundRateLimit>>,
    mut commands: Commands,
    mut dispatcher: ResMut<PacketDispatcher>,
    mut telemetry: ResMut<BridgeTelemetry>,
) {
    let rate_limit = rate_limit.as_deref().copied().unwrap_or_default();
    for (entity, mut conn, mut rate, &state) in &mut query {
        if state == ConnectionState::Game {
            continue;
        }
        for _ in 0..PRE_GAME_FRAMES_PER_PASS {
            match conn.raw.try_recv() {
                Ok(Some(pkt)) => {
                    if !rate.count(pkt.timestamp, rate_limit) {
                        conn.disconnect(state, InboundRateLimit::reason()).ok();
                        commands.entity(entity).remove::<ServerSideConnection>();
                        telemetry.kick_flood_total += 1;
                        break;
                    }
                    match dispatcher.dispatch_for(
                        conn.raw.login_version(),
                        state,
                        pkt.id,
                        &pkt.payload,
                    ) {
                        Ok(Some(trigger)) => trigger.raise_arrived(
                            commands.reborrow(),
                            entity,
                            pkt.payload,
                            pkt.timestamp,
                        ),
                        Ok(None) => {}
                        Err(malformed) => {
                            conn.reject(state, &malformed);
                            commands.entity(entity).remove::<ServerSideConnection>();
                            break;
                        }
                    }
                    if dispatcher.ends_state(state, pkt.id) {
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    warn!("disconnecting client: {e}");
                    commands.entity(entity).despawn();
                    break;
                }
            }
        }
    }
}
