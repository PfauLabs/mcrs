use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_resource_id::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitRecordState {
    last_tick: u64,
    last_damage_type: Option<Id<DamageType>>,
    strikes: u16,
}

const _: () = assert!(size_of::<HitRecordState>() <= 16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastHit {
    pub tick: u64,
    pub damage_type: Id<DamageType>,
}

impl Default for HitRecordState {
    fn default() -> Self {
        Self {
            last_tick: 0,
            last_damage_type: None,
            strikes: 0,
        }
    }
}

impl HitRecordState {
    #[must_use]
    pub fn last(&self) -> Option<LastHit> {
        self.last_damage_type.map(|damage_type| LastHit {
            tick: self.last_tick,
            damage_type,
        })
    }

    #[must_use]
    pub fn strikes(&self) -> u16 {
        self.strikes
    }

    pub fn strike(&mut self) {
        self.strikes = self.strikes.wrapping_add(1);
    }

    pub fn accept(&mut self, tick: u64, damage_type: Id<DamageType>) {
        self.last_tick = tick;
        self.last_damage_type = Some(damage_type);
    }
}
