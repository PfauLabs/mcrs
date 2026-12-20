use bevy_ecs::message::Message;
use mcrs_voxel::ColumnPos;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnUnproduced(pub ColumnPos);
