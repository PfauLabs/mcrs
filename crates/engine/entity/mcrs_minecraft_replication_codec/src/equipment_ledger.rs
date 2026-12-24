use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use bytes::Bytes;
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_protocol::Result;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEquipment;
use mcrs_minecraft_replication::{SeenStacks, record, wire_id};

use crate::delivery::Delivery;
use crate::hold_set::HoldSet;

#[derive(Debug, Default)]
pub(crate) struct EquipmentLedger {
    seen: BTreeMap<EntityId, SeenStacks>,
    unsent: BTreeMap<EntityId, SeenStacks>,
    up_to_date: BTreeSet<(EntityId, ViewerId)>,
}

impl EquipmentLedger {
    pub(crate) fn record(&mut self, subject: EntityId, stacks: &SeenStacks) {
        let sent = self.seen.insert(subject, stacks.clone());
        self.unsent
            .entry(subject)
            .or_insert_with(|| sent.unwrap_or_default());
    }

    pub(crate) fn restart(&mut self, subject: EntityId) {
        match self.unsent.get_mut(&subject) {
            Some(sent) => *sent = SeenStacks::default(),
            None => {
                self.seen.remove(&subject);
            }
        }
    }

    pub(crate) fn forget(&mut self, subject: EntityId) {
        self.seen.remove(&subject);
        self.unsent.remove(&subject);
    }

    pub(crate) fn spawn_packet(
        &mut self,
        viewer: ViewerId,
        subject: EntityId,
    ) -> Result<Option<Bytes>> {
        if self.unsent.contains_key(&subject) {
            self.up_to_date.insert((subject, viewer));
        }
        match self.seen.get(&subject) {
            Some(seen) => changes(subject, seen, &SeenStacks::default()),
            None => Ok(None),
        }
    }

    pub(crate) fn send(
        &mut self,
        is_known: impl Fn(EntityId) -> bool,
        holds: &HoldSet,
        delivery: &mut Delivery,
    ) {
        let up_to_date = mem::take(&mut self.up_to_date);
        for (subject, sent) in mem::take(&mut self.unsent) {
            if !is_known(subject) {
                self.seen.remove(&subject);
                continue;
            }
            let holders = holds.holders(subject);
            let Some(seen) = self.seen.get(&subject).filter(|_| !holders.is_empty()) else {
                continue;
            };
            match changes(subject, seen, &sent) {
                Ok(Some(packet)) => {
                    for &viewer in holders {
                        if !up_to_date.contains(&(subject, viewer)) {
                            delivery.owe(viewer, packet.clone());
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!("the equipment of an entity did not encode: {error:#}");
                }
            }
        }
    }
}

fn changes(subject: EntityId, seen: &SeenStacks, sent: &SeenStacks) -> Result<Option<Bytes>> {
    let slots = seen.changed_from(sent);
    if slots.is_empty() {
        return Ok(None);
    }
    record(&ClientboundSetEquipment {
        entity_id: wire_id(subject),
        slots,
    })
    .map(Some)
}
