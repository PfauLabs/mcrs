use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use bytes::Bytes;
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_protocol::Result;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEquipment;
use mcrs_minecraft_replication::{WornStacks, record, wire_id};

use crate::delivery::Delivery;
use crate::hold_set::HoldSet;

#[derive(Debug, Default)]
pub(crate) struct EquipmentLedger {
    worn: BTreeMap<EntityId, WornStacks>,
    unsent: BTreeMap<EntityId, WornStacks>,
    up_to_date: BTreeSet<(EntityId, ViewerId)>,
}

impl EquipmentLedger {
    pub(crate) fn record(&mut self, subject: EntityId, stacks: &WornStacks) {
        let sent = self.worn.insert(subject, stacks.clone());
        self.unsent
            .entry(subject)
            .or_insert_with(|| sent.unwrap_or_default());
    }

    pub(crate) fn forget(&mut self, subject: EntityId) {
        self.worn.remove(&subject);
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
        match self.worn.get(&subject) {
            Some(worn) => changes(subject, worn, &WornStacks::default()),
            None => Ok(None),
        }
    }

    pub(crate) fn send(&mut self, holds: &HoldSet, delivery: &mut Delivery) {
        let up_to_date = mem::take(&mut self.up_to_date);
        for (subject, sent) in mem::take(&mut self.unsent) {
            let holders = holds.holders(subject);
            let Some(worn) = self.worn.get(&subject).filter(|_| !holders.is_empty()) else {
                continue;
            };
            match changes(subject, worn, &sent) {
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

fn changes(subject: EntityId, worn: &WornStacks, sent: &WornStacks) -> Result<Option<Bytes>> {
    let slots = worn.changed_from(sent);
    if slots.is_empty() {
        return Ok(None);
    }
    record(&ClientboundSetEquipment {
        entity_id: wire_id(subject),
        slots,
    })
    .map(Some)
}
