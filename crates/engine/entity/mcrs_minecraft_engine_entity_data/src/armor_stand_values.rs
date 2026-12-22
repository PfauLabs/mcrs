use glam::Vec3;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::entity_data_index::{
    ARMOR_STAND_FLAG_ARMS, ARMOR_STAND_FLAG_MARKER, ARMOR_STAND_FLAG_NO_BASE_PLATE,
    ARMOR_STAND_FLAG_SMALL,
};

use crate::entry_value::{entry_value, flag_value};

flag_value!(Small = ARMOR_STAND_FLAG_SMALL);
flag_value!(ShowArms = ARMOR_STAND_FLAG_ARMS);
flag_value!(NoBasePlate = ARMOR_STAND_FLAG_NO_BASE_PLATE);
flag_value!(Marker = ARMOR_STAND_FLAG_MARKER);
entry_value!(HeadPose(Vec3) = Vec3::ZERO => MetaDataValue::Rotations);
entry_value!(BodyPose(Vec3) = Vec3::ZERO => MetaDataValue::Rotations);
entry_value!(LeftArmPose(Vec3) = Vec3::new(-10.0, 0.0, -10.0) => MetaDataValue::Rotations);
entry_value!(RightArmPose(Vec3) = Vec3::new(-15.0, 0.0, 10.0) => MetaDataValue::Rotations);
entry_value!(LeftLegPose(Vec3) = Vec3::new(-1.0, 0.0, -1.0) => MetaDataValue::Rotations);
entry_value!(RightLegPose(Vec3) = Vec3::new(1.0, 0.0, 1.0) => MetaDataValue::Rotations);
