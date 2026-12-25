use mcrs_engine_tile_delta::{CrowdTable, Part, is_update_due};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_replication::{Pose, wire_id};

use crate::delta_base::DeltaBase;
use crate::move_choice::{Resync, SYNC_INTERVAL_TICKS};

#[derive(Clone, Debug)]
pub(crate) struct Motion {
    latest: Pose,
    base: DeltaBase,
    synced: u64,
}

impl Motion {
    pub(crate) fn new(pose: &Pose, tick: u64) -> Self {
        Self {
            latest: *pose,
            base: DeltaBase::new(pose),
            synced: tick,
        }
    }

    pub(crate) fn position(&self) -> [f64; 3] {
        self.latest.position.to_array()
    }

    pub(crate) fn spawn_base(&self) -> &DeltaBase {
        &self.base
    }

    pub(crate) fn record(&mut self, pose: &Pose) {
        self.latest = *pose;
    }

    pub(crate) fn restart(&mut self, tick: u64) {
        *self = Self::new(&self.latest, tick);
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.base == DeltaBase::new(&self.latest)
    }

    pub(crate) fn write_due(&mut self, subject: EntityId, tick: u64, table: &mut CrowdTable) {
        if self.is_settled() || !is_update_due(subject, tick) {
            return;
        }
        let resync = if tick.wrapping_sub(self.synced) >= SYNC_INTERVAL_TICKS {
            self.synced = tick;
            Resync::Due
        } else {
            Resync::NotDue
        };
        table.write(subject, Part::Update, |bytes| {
            if let Err(error) = self
                .base
                .advance(wire_id(subject), &self.latest, resync, bytes)
            {
                tracing::warn!("a move of a player did not encode: {error:#}");
            }
        });
    }
}
