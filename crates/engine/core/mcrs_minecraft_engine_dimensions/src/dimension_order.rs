use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::Autosave;

use crate::dimension_template::{DimensionTemplate, OpenAtStart};

#[derive(Clone, Debug)]
pub enum DimensionAction {
    Create(Box<DimensionTemplate>),
    Open,
    OpenOrCreate(Box<DimensionTemplate>),
    Save,
    Evict,
    Close,
    Delete,
    SetAutosave(Autosave),
    SetOpenAtStart(OpenAtStart),
}

#[derive(Clone, Debug)]
pub struct DimensionOrder {
    pub request: Entity,
    pub key: ResourceKeyBuf<Dimension>,
    pub action: DimensionAction,
}

#[derive(Resource, Debug, Default)]
pub struct DimensionOrders(pub Vec<DimensionOrder>);
