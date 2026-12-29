use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_environment_damage::Air;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::client_information::DisplayedSkinParts;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    AIR_SUPPLY, HEALTH, PLAYER_MAIN_ARM, PLAYER_SKIN_PARTS, POSE, SHARED_FLAGS,
};

const CLIENT_DEFAULT_HEALTH: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerEntries {
    pub shared_flags: u8,
    pub air: Option<Air>,
    pub pose: Pose,
    pub health: Option<f32>,
    pub main_arm: Option<MainArm>,
    pub skin_parts: Option<DisplayedSkinParts>,
}

impl PartialEq for PlayerEntries {
    fn eq(&self, other: &Self) -> bool {
        self.shared_flags == other.shared_flags
            && self.air == other.air
            && self.pose == other.pose
            && self.health.map(f32::to_bits) == other.health.map(f32::to_bits)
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
            unknown_to_viewers(air, sent.air, Air::default()).map(air_entry),
            (pose != sent.pose).then(|| pose_entry(pose)),
            unknown_to_viewers(
                health.map(f32::to_bits),
                sent.health.map(f32::to_bits),
                CLIENT_DEFAULT_HEALTH.to_bits(),
            )
            .map(|bits| health_entry(f32::from_bits(bits))),
            unknown_to_viewers(main_arm, sent.main_arm, MainArm::default()).map(main_arm_entry),
            unknown_to_viewers(skin_parts, sent.skin_parts, DisplayedSkinParts::new())
                .map(skin_parts_entry),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

fn unknown_to_viewers<T: Copy + PartialEq>(
    current: Option<T>,
    sent: Option<T>,
    client_default: T,
) -> Option<T> {
    current.filter(|&value| value != sent.unwrap_or(client_default))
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
