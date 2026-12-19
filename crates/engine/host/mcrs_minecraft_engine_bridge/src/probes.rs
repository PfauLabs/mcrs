use std::time::Duration;

use bevy_ecs::component::Component;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_move_report::Serverbound;
use mcrs_minecraft_move_validate::{Acknowledged, Action, Checked, MoveGuard, Report};
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_network_server::{PingLimits, PlayPings};

use crate::bridge_queue::QueuedPacket;

#[derive(Component, Debug)]
pub struct Probes {
    guard: MoveGuard,
    pings: PlayPings,
    origin: Instant,
}

impl Default for Probes {
    fn default() -> Self {
        Self::new(PlayPings::new(PingLimits::default()))
    }
}

impl Probes {
    #[must_use]
    pub fn new(pings: PlayPings) -> Self {
        Self {
            guard: MoveGuard::new(),
            pings,
            origin: Instant::now(),
        }
    }

    #[must_use]
    fn since_origin(&self, at: Instant) -> Duration {
        at.saturating_duration_since(self.origin)
    }

    pub(crate) fn acknowledged_tick(&self) -> u64 {
        self.pings.acknowledged_tick()
    }

    pub(crate) fn overdue(&self, at: Instant) -> bool {
        self.pings.overdue(self.since_origin(at))
    }

    pub(crate) fn ping_before_writes(&mut self, at: Instant) -> Option<i32> {
        self.pings.ping(self.since_origin(at))
    }

    pub(crate) fn sent(&mut self, queued: &QueuedPacket) {
        if queued.changes_prediction() {
            self.guard.change(self.pings.tick());
            return;
        }
        match queued {
            QueuedPacket::Payload(PacketPayload::PlayerPosition(teleport)) => {
                self.guard.teleport_sent(teleport.teleport_id.0);
            }
            QueuedPacket::Payload(PacketPayload::Respawn(_)) => self.guard.respawned(),
            _ => {}
        }
    }

    pub(crate) fn end_tick(&mut self, at: Instant) -> Option<i32> {
        let now = self.since_origin(at);
        self.guard.end_server_tick(now);
        self.pings.end_tick(now)
    }

    pub(crate) fn check(
        &mut self,
        checked: &Checked,
        arrival: Instant,
        reports: &mut Vec<Report>,
    ) -> Action {
        if let Serverbound::Pong(id) = checked.packet
            && self.pings.answer(id)
        {
            return Action::Drop;
        }
        let now = self.since_origin(arrival);
        let acknowledged = Acknowledged {
            tick: self.pings.acknowledged_tick(),
            sent_at: self.pings.acknowledged_sent_at(),
        };
        self.guard.serverbound(checked, now, acknowledged, reports)
    }
}
