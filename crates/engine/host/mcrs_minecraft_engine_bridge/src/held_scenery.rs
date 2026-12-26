use std::collections::VecDeque;

use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bus::{SceneryGrant, SceneryPlace};

use crate::bridge_queue::QueuedPacket;

#[derive(Default)]
pub(crate) struct HeldScenery(Vec<PlacedScenery>);

struct PlacedScenery {
    place: SceneryPlace,
    packets: VecDeque<QueuedPacket>,
    unreported_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reported {
    Before,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UnreportedScenery {
    pub(crate) connection: Entity,
    pub(crate) place: SceneryPlace,
}

impl HeldScenery {
    #[must_use]
    pub(crate) fn hold(&mut self, place: SceneryPlace, packet: QueuedPacket) -> Reported {
        let bytes = packet.byte_len().max(1);
        let held = self.0.iter_mut().find(|held| held.place == place);
        let Some(held) = held else {
            self.0.push(PlacedScenery {
                place,
                packets: VecDeque::from([packet]),
                unreported_bytes: bytes,
            });
            return Reported::Never;
        };
        let reported = if held.unreported_bytes == 0 {
            Reported::Never
        } else {
            Reported::Before
        };
        held.packets.push_back(packet);
        held.unreported_bytes = held.unreported_bytes.saturating_add(bytes);
        reported
    }

    pub(crate) fn report(&mut self, place: SceneryPlace) -> usize {
        self.0
            .iter_mut()
            .find(|held| held.place == place)
            .map_or(0, |held| std::mem::take(&mut held.unreported_bytes))
    }

    pub(crate) fn grant(
        &mut self,
        SceneryGrant { place, bytes }: SceneryGrant,
        mut send: impl FnMut(QueuedPacket),
    ) {
        let Some(at) = self.0.iter().position(|held| held.place == place) else {
            return;
        };
        let mut left = bytes;
        while left > 0
            && let Some(held) = self.0.get_mut(at)
        {
            let Some(packet) = held.packets.pop_front() else {
                break;
            };
            left = left.saturating_sub(packet.byte_len().max(1));
            send(packet);
        }
        if self.0.get(at).is_some_and(|held| held.packets.is_empty()) {
            self.0.swap_remove(at);
        }
        if self.0.is_empty() {
            self.0 = Vec::new();
        }
    }

    pub(crate) fn take_all(&mut self) -> impl Iterator<Item = QueuedPacket> {
        std::mem::take(&mut self.0)
            .into_iter()
            .flat_map(|held| held.packets)
    }
}
