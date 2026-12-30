use bevy_ecs::component::Component;
use glam::{Quat, Vec3, Vec4};
use mcrs_minecraft_core::LightLevel;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_text::RgbColor;
use mcrs_voxel::BlockStateId;

use crate::entry_value::{EntryData, EntryValue, byte, entry_value, var_int};

entry_value!(InterpolationStart(i32) = 0 => var_int);
entry_value!(InterpolationDuration(i32) = 0 => var_int);
entry_value!(TeleportDuration(i32) = 0 => var_int);
entry_value!(Translation(Vec3) = Vec3::ZERO => MetaDataValue::Vec3);
entry_value!(DisplayScale(Vec3) = Vec3::ONE => MetaDataValue::Vec3);
entry_value!(LeftRotation(Quat) = Quat::IDENTITY => quaternion);
entry_value!(RightRotation(Quat) = Quat::IDENTITY => quaternion);
entry_value!(ViewRange(f32) = 1.0 => MetaDataValue::Float);
entry_value!(ShadowRadius(f32) = 0.0 => MetaDataValue::Float);
entry_value!(ShadowStrength(f32) = 1.0 => MetaDataValue::Float);
entry_value!(CullingWidth(f32) = 0.0 => MetaDataValue::Float);
entry_value!(CullingHeight(f32) = 0.0 => MetaDataValue::Float);
entry_value!(OutlineColor(Option<RgbColor>) = None => outline);
entry_value!(ShownBlock(BlockStateId) = BlockStateId::AIR => block_state);

fn quaternion(rotation: Quat) -> MetaDataValue<'static> {
    MetaDataValue::Quaternion(Vec4::from(rotation))
}

fn block_state(state: BlockStateId) -> MetaDataValue<'static> {
    MetaDataValue::BlockState(state.into())
}

fn outline(color: Option<RgbColor>) -> MetaDataValue<'static> {
    var_int(color.map_or(-1, |color| {
        i32::from_be_bytes([0, color.r, color.g, color.b])
    }))
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
#[repr(u8)]
pub enum Billboard {
    #[default]
    Fixed,
    Vertical,
    Horizontal,
    Center,
}

impl EntryValue for Billboard {
    fn entry(&self) -> EntryData {
        EntryData::Value(byte(*self as u8))
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
pub enum Brightness {
    #[default]
    World,
    Fixed {
        block: LightLevel,
        sky: LightLevel,
    },
}

impl EntryValue for Brightness {
    fn entry(&self) -> EntryData {
        EntryData::Value(var_int(match self {
            Self::World => -1,
            Self::Fixed { block, sky } => i32::from(block.get()) << 4 | i32::from(sky.get()) << 20,
        }))
    }
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[component(immutable)]
pub struct ShownItem(pub WireStack);

impl Default for ShownItem {
    fn default() -> Self {
        Self(WireStack::EMPTY)
    }
}

impl EntryValue for ShownItem {
    fn entry(&self) -> EntryData {
        EntryData::Value(MetaDataValue::Slot(self.0.clone()))
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(immutable)]
#[repr(u8)]
pub enum ItemDisplayContext {
    #[default]
    None,
    ThirdPersonLeftHand,
    ThirdPersonRightHand,
    FirstPersonLeftHand,
    FirstPersonRightHand,
    Head,
    Gui,
    Ground,
    Fixed,
    OnShelf,
}

impl EntryValue for ItemDisplayContext {
    fn entry(&self) -> EntryData {
        EntryData::Value(byte(*self as u8))
    }
}
