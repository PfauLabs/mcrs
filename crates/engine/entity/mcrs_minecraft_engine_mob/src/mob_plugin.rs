use crate::entity_index::EntityIndex;
use crate::entity_index::forget_entity;
use crate::entity_index::index_entity;
use crate::mob_messages::MobSpawned;
use crate::mob_messages::MobSwung;
use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use mcrs_minecraft_engine_tick::TickSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct MobPlugin;

impl Plugin for MobPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EntityIndex>();
        app.add_message::<MobSpawned>();
        app.add_message::<MobSwung>();
        app.add_observer(index_entity);
        app.add_observer(forget_entity);
        app.configure_sets(FixedUpdate, MobPublish.in_set(TickSet::Project));
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MobPublish;
