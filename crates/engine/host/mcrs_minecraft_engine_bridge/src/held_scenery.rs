use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_bus::{SceneryGrant, SceneryPlace};

use crate::bridge_queue::QueuedPacket;

#[derive(Default)]
pub(crate) struct HeldScenery(Vec<HeldPacket>);

struct HeldPacket {
    place: SceneryPlace,
    packet: QueuedPacket,
    reported: Reported,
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

impl HeldPacket {
    fn byte_len(&self) -> usize {
        self.packet.byte_len().max(1)
    }
}

impl HeldScenery {
    #[must_use]
    pub(crate) fn hold(&mut self, place: SceneryPlace, packet: QueuedPacket) -> Reported {
        let awaits_report = self
            .0
            .iter()
            .any(|held| held.place == place && held.reported == Reported::Never);
        self.0.push(HeldPacket {
            place,
            packet,
            reported: Reported::Never,
        });
        if awaits_report {
            Reported::Before
        } else {
            Reported::Never
        }
    }

    pub(crate) fn report(&mut self, place: SceneryPlace) -> usize {
        self.0
            .iter_mut()
            .filter(|held| held.place == place && held.reported == Reported::Never)
            .fold(0, |bytes, held| {
                held.reported = Reported::Before;
                bytes.saturating_add(held.byte_len())
            })
    }

    pub(crate) fn grant(
        &mut self,
        SceneryGrant { place, bytes }: SceneryGrant,
        mut send: impl FnMut(QueuedPacket),
    ) {
        let mut left = bytes;
        let granted = self.0.extract_if(.., |held| {
            let is_granted = left > 0 && held.place == place;
            if is_granted {
                left = left.saturating_sub(held.byte_len());
            }
            is_granted
        });
        granted.for_each(|held| send(held.packet));
        if self.0.is_empty() {
            self.0 = Vec::new();
        }
    }

    pub(crate) fn take_all(&mut self) -> impl Iterator<Item = QueuedPacket> {
        std::mem::take(&mut self.0)
            .into_iter()
            .map(|held| held.packet)
    }
}
