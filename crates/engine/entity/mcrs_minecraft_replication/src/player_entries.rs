use mcrs_minecraft_damage::Air;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    AIR_SUPPLY, HEALTH, LIVING_FLAGS, POSE, SHARED_FLAGS,
};

const DEFAULT_HEALTH: f32 = 1.0;

#[derive(Clone, Copy, Debug)]
pub struct PlayerEntries {
    pub shared_flags: u8,
    pub air: Air,
    pub pose: Pose,
    pub living_flags: u8,
    pub health: f32,
}

impl Default for PlayerEntries {
    fn default() -> Self {
        Self {
            shared_flags: 0,
            air: Air::default(),
            pose: Pose::default(),
            living_flags: 0,
            health: DEFAULT_HEALTH,
        }
    }
}

impl PartialEq for PlayerEntries {
    fn eq(&self, other: &Self) -> bool {
        self.shared_flags == other.shared_flags
            && self.air == other.air
            && self.pose == other.pose
            && self.living_flags == other.living_flags
            && self.health.to_bits() == other.health.to_bits()
    }
}

impl PlayerEntries {
    #[must_use]
    pub fn changed_from(&self, sent: Option<&Self>) -> Vec<MetadataEntry<'static>> {
        let mut entries = Vec::new();
        if sent.is_none_or(|sent| self.shared_flags != sent.shared_flags) {
            entries.push(MetadataEntry {
                index: SHARED_FLAGS,
                value: MetaDataValue::Byte(self.shared_flags.cast_signed()),
            });
        }
        if sent.is_none_or(|sent| self.air != sent.air) {
            entries.push(MetadataEntry {
                index: AIR_SUPPLY,
                value: MetaDataValue::VarInt(VarInt(i32::from(self.air.ticks()))),
            });
        }
        if sent.is_none_or(|sent| self.pose != sent.pose) {
            entries.push(MetadataEntry {
                index: POSE,
                value: MetaDataValue::Pose(self.pose),
            });
        }
        if sent.is_none_or(|sent| self.living_flags != sent.living_flags) {
            entries.push(MetadataEntry {
                index: LIVING_FLAGS,
                value: MetaDataValue::Byte(self.living_flags.cast_signed()),
            });
        }
        if sent.is_none_or(|sent| self.health.to_bits() != sent.health.to_bits()) {
            entries.push(MetadataEntry {
                index: HEALTH,
                value: MetaDataValue::Float(self.health),
            });
        }
        entries
    }
}
