use mcrs_engine_crowd::Band;
use mcrs_engine_tile_delta::{CrowdTable, Part};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_replication::{Pose, wire_id};

use crate::delta_base::DeltaBase;
use crate::move_choice::{Resync, SYNC_INTERVAL_TICKS};

#[derive(Clone, Debug)]
pub(crate) struct Motion {
    latest: Pose,
    near: DeltaBase,
    middle: DeltaBase,
    far: DeltaBase,
    synced: u64,
}

impl Motion {
    pub(crate) fn new(pose: &Pose, tick: u64) -> Self {
        let base = DeltaBase::new(pose);
        Self {
            latest: *pose,
            near: base,
            middle: base,
            far: base,
            synced: tick,
        }
    }

    pub(crate) fn position(&self) -> [f64; 3] {
        self.latest.position.to_array()
    }

    pub(crate) fn spawn_base(&self) -> &DeltaBase {
        &self.near
    }

    pub(crate) fn record(&mut self, pose: &Pose) {
        self.latest = *pose;
    }

    pub(crate) fn restart(&mut self, tick: u64) {
        *self = Self::new(&self.latest, tick);
    }

    pub(crate) fn is_settled(&self) -> bool {
        let latest = DeltaBase::new(&self.latest);
        [self.near, self.middle, self.far] == [latest; 3]
    }

    pub(crate) fn write_due(&mut self, subject: EntityId, tick: u64, table: &mut CrowdTable) {
        if self.is_settled() {
            return;
        }
        let is_sync_due = Band::Far.is_due(subject, tick)
            && tick.wrapping_sub(self.synced) >= SYNC_INTERVAL_TICKS;
        let resync = if is_sync_due {
            self.synced = tick;
            Resync::Due
        } else {
            Resync::NotDue
        };
        let bases = [&mut self.near, &mut self.middle, &mut self.far];
        for (band, base) in Band::ALL.into_iter().zip(bases) {
            if !band.is_due(subject, tick) {
                continue;
            }
            table.write(subject, Part::Update(band), |bytes| {
                if let Err(error) = base.advance(wire_id(subject), &self.latest, resync, bytes) {
                    tracing::warn!("a move of a player did not encode: {error:#}");
                }
            });
        }
    }
}
