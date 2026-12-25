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
    pub fn for_own_player(&self) -> [MetadataEntry<'static>; 5] {
        let [shared_flags, air, _pose, health, main_arm, skin_parts] = self.all();
        [shared_flags, air, health, main_arm, skin_parts]
    }

    fn all(&self) -> [MetadataEntry<'static>; 6] {
        let &Self {
            shared_flags,
            air,
            pose,
            health,
            main_arm,
            skin_parts,
        } = self;
        [
            MetadataEntry {
                index: SHARED_FLAGS,
                value: MetaDataValue::Byte(shared_flags.cast_signed()),
            },
            MetadataEntry {
                index: AIR_SUPPLY,
                value: MetaDataValue::VarInt(VarInt(i32::from(air.ticks()))),
            },
            MetadataEntry {
                index: POSE,
                value: MetaDataValue::Pose(pose),
            },
            MetadataEntry {
                index: HEALTH,
                value: MetaDataValue::Float(health),
            },
            MetadataEntry {
                index: PLAYER_MAIN_ARM,
                value: MetaDataValue::HumanoidArm(main_arm),
            },
            MetadataEntry {
                index: PLAYER_SKIN_PARTS,
                value: MetaDataValue::Byte(skin_parts.into_bits().cast_signed()),
            },
        ]
    }

    #[must_use]
    pub fn changed_for_viewers(&self, sent: &Self) -> Vec<MetadataEntry<'static>> {
        self.all()
            .into_iter()
            .zip(sent.all())
            .filter_map(|(current, sent)| (current != sent).then_some(current))
            .collect()
    }
}
