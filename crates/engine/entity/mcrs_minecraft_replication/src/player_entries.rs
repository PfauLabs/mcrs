use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{AIR_SUPPLY, HEALTH, POSE, SHARED_FLAGS};

const DEFAULT_HEALTH: f32 = 1.0;
const DEFAULT_AIR_SUPPLY: i16 = 300;

#[derive(Clone, Copy, Debug)]
pub struct PlayerEntries {
    pub shared_flags: u8,
    pub air_supply: i16,
    pub pose: Pose,
    pub health: f32,
}

impl Default for PlayerEntries {
    fn default() -> Self {
        Self {
            shared_flags: 0,
            air_supply: DEFAULT_AIR_SUPPLY,
            pose: Pose::default(),
            health: DEFAULT_HEALTH,
        }
    }
}

impl PartialEq for PlayerEntries {
    fn eq(&self, other: &Self) -> bool {
        self.shared_flags == other.shared_flags
            && self.air_supply == other.air_supply
            && self.pose == other.pose
            && self.health.to_bits() == other.health.to_bits()
    }
}

impl PlayerEntries {
    #[must_use]
    pub fn changed_from(&self, sent: &Self) -> Vec<MetadataEntry<'static>> {
        let mut entries = Vec::new();
        if self.shared_flags != sent.shared_flags {
            entries.push(MetadataEntry {
                index: SHARED_FLAGS,
                value: MetaDataValue::Byte(self.shared_flags.cast_signed()),
            });
        }
        if self.air_supply != sent.air_supply {
            entries.push(MetadataEntry {
                index: AIR_SUPPLY,
                value: MetaDataValue::VarInt(VarInt(i32::from(self.air_supply))),
            });
        }
        if self.pose != sent.pose {
            entries.push(MetadataEntry {
                index: POSE,
                value: MetaDataValue::Pose(self.pose),
            });
        }
        if self.health.to_bits() != sent.health.to_bits() {
            entries.push(MetadataEntry {
                index: HEALTH,
                value: MetaDataValue::Float(self.health),
            });
        }
        entries
    }
}
