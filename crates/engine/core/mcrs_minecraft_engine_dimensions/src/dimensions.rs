use bevy_ecs::change_detection::{Res, ResMut};
use bevy_ecs::system::{Commands, EntityCommands, SystemParam};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::{ResourceKey, ResourceKeyBuf};
use mcrs_minecraft_resource_id::Namer;
use mcrs_minecraft_save::Autosave;
use mcrs_minecraft_world_preset::registry_keys::WorldPreset as WorldPresetKey;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;

use crate::dimension_answer::DimensionError;
use crate::dimension_order::{DimensionAction, DimensionOrder, DimensionOrders};
use crate::dimension_template::{DimensionTemplate, OpenAtStart};

#[derive(SystemParam)]
pub struct Dimensions<'w, 's> {
    commands: Commands<'w, 's>,
    orders: ResMut<'w, DimensionOrders>,
    registries: Option<Res<'w, CurrentRegistries>>,
}

impl Dimensions<'_, '_> {
    pub fn create(
        &mut self,
        key: ResourceKeyBuf<Dimension>,
        template: DimensionTemplate,
    ) -> EntityCommands<'_> {
        self.order(key, DimensionAction::Create(Box::new(template)))
    }

    pub fn open(&mut self, key: ResourceKeyBuf<Dimension>) -> EntityCommands<'_> {
        self.order(key, DimensionAction::Open)
    }

    pub fn open_or_create(
        &mut self,
        key: ResourceKeyBuf<Dimension>,
        template: DimensionTemplate,
    ) -> EntityCommands<'_> {
        self.order(key, DimensionAction::OpenOrCreate(Box::new(template)))
    }

    pub fn save(&mut self, key: ResourceKeyBuf<Dimension>) -> EntityCommands<'_> {
        self.order(key, DimensionAction::Save)
    }

    pub fn evict(&mut self, key: ResourceKeyBuf<Dimension>) -> EntityCommands<'_> {
        self.order(key, DimensionAction::Evict)
    }

    pub fn close(&mut self, key: ResourceKeyBuf<Dimension>) -> EntityCommands<'_> {
        self.order(key, DimensionAction::Close)
    }

    pub fn delete(&mut self, key: ResourceKeyBuf<Dimension>) -> EntityCommands<'_> {
        self.order(key, DimensionAction::Delete)
    }

    pub fn set_autosave(
        &mut self,
        key: ResourceKeyBuf<Dimension>,
        autosave: Autosave,
    ) -> EntityCommands<'_> {
        self.order(key, DimensionAction::SetAutosave(autosave))
    }

    pub fn set_open_at_start(
        &mut self,
        key: ResourceKeyBuf<Dimension>,
        open_at_start: OpenAtStart,
    ) -> EntityCommands<'_> {
        self.order(key, DimensionAction::SetOpenAtStart(open_at_start))
    }

    pub fn template(
        &self,
        preset: ResourceKey<'_, WorldPresetKey>,
        dimension: &ResourceKeyBuf<Dimension>,
    ) -> Result<DimensionTemplate, DimensionError> {
        let registries = self
            .registries
            .as_ref()
            .ok_or(DimensionError::NoRegistries)?;
        let entry = registries
            .registry::<WorldPreset>()
            .and_then(|presets| presets.get(presets.by_name(preset.location())?))
            .and_then(|preset| preset.dimensions.get(dimension))
            .ok_or_else(|| DimensionError::NoPresetDimension {
                preset: preset.location().to_buf(),
                dimension: dimension.clone(),
            })?;
        let dimension_type = registries
            .name(entry.dimension_type)
            .ok_or(DimensionError::NoRegistries)?;
        Ok(DimensionTemplate {
            dimension_type: ResourceKeyBuf::from_location(dimension_type.clone()),
            ..DimensionTemplate::from_generator(entry.generator.clone())
        })
    }

    fn order(
        &mut self,
        key: ResourceKeyBuf<Dimension>,
        action: DimensionAction,
    ) -> EntityCommands<'_> {
        let request = self.commands.spawn_empty();
        self.orders.0.push(DimensionOrder {
            request: request.id(),
            key,
            action,
        });
        request
    }
}
