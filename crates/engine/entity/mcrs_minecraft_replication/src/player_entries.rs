use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::client_information::DisplayedSkinParts;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    AIR_SUPPLY, HEALTH, PLAYER_MAIN_ARM, PLAYER_SKIN_PARTS, POSE, SHARED_FLAGS,
};

const DEFAULT_HEALTH: f32 = 1.0;

#[derive(Clone, Copy, Debug)]
pub struct PlayerEntries {
    pub shared_flags: u8,
    pub air: Air,
    pub pose: Pose,
    pub health: f32,
    pub main_arm: MainArm,
    pub skin_parts: DisplayedSkinParts,
}

impl Default for PlayerEntries {
    fn default() -> Self {
        Self {
            shared_flags: 0,
            air: Air::default(),
            pose: Pose::default(),
            health: DEFAULT_HEALTH,
            main_arm: MainArm::default(),
            skin_parts: DisplayedSkinParts::new(),
        }
    }
}

impl PartialEq for PlayerEntries {
    fn eq(&self, other: &Self) -> bool {
        self.shared_flags == other.shared_flags
            && self.air == other.air
            && self.pose == other.pose
            && self.health.to_bits() == other.health.to_bits()
            && self.main_arm == other.main_arm
            && self.skin_parts == other.skin_parts
    }
}

impl PlayerEntries {
    #[must_use]
    pub fn changed_for_viewers(&self, sent: &Self) -> Vec<MetadataEntry<'static>> {
        let &Self {
            shared_flags,
            air,
            pose,
            health,
            main_arm,
            skin_parts,
        } = self;
        [
            (shared_flags != sent.shared_flags).then(|| shared_flags_entry(shared_flags)),
            (air != sent.air).then(|| air_entry(air)),
            (pose != sent.pose).then(|| pose_entry(pose)),
            (health.to_bits() != sent.health.to_bits()).then(|| health_entry(health)),
            (main_arm != sent.main_arm).then(|| main_arm_entry(main_arm)),
            (skin_parts != sent.skin_parts).then(|| skin_parts_entry(skin_parts)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

#[must_use]
pub fn shared_flags_entry(shared_flags: u8) -> MetadataEntry<'static> {
    MetadataEntry {
        index: SHARED_FLAGS,
        value: MetaDataValue::Byte(shared_flags.cast_signed()),
    }
}

#[must_use]
pub fn air_entry(air: Air) -> MetadataEntry<'static> {
    MetadataEntry {
        index: AIR_SUPPLY,
        value: MetaDataValue::VarInt(VarInt(i32::from(air.ticks()))),
    }
}

#[must_use]
pub fn pose_entry(pose: Pose) -> MetadataEntry<'static> {
    MetadataEntry {
        index: POSE,
        value: MetaDataValue::Pose(pose),
    }
}

#[must_use]
pub fn health_entry(health: f32) -> MetadataEntry<'static> {
    MetadataEntry {
        index: HEALTH,
        value: MetaDataValue::Float(health),
    }
}

#[must_use]
pub fn main_arm_entry(main_arm: MainArm) -> MetadataEntry<'static> {
    MetadataEntry {
        index: PLAYER_MAIN_ARM,
        value: MetaDataValue::HumanoidArm(main_arm),
    }
}

#[must_use]
pub fn skin_parts_entry(skin_parts: DisplayedSkinParts) -> MetadataEntry<'static> {
    MetadataEntry {
        index: PLAYER_SKIN_PARTS,
        value: MetaDataValue::Byte(skin_parts.into_bits().cast_signed()),
    }
}
