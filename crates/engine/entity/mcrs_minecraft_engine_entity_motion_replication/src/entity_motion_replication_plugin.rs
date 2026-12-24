use bevy_app::App;
use bevy_app::FixedPostUpdate;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::{ParamBuilder, QueryParamBuilder, SystemParamBuilder};
use mcrs_minecraft_engine_damage::{DamageSet, Damaged};
use mcrs_minecraft_engine_dimension::CellEntityIds;
use mcrs_minecraft_engine_entity_data::{EntityDataPlugin, entries_changed};
use mcrs_minecraft_engine_entity_motion::Still;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_mob::MobPublish;
use mcrs_minecraft_engine_mob::MobSpawned;
use mcrs_minecraft_engine_mob::MobSwung;
use mcrs_minecraft_engine_mob_attributes::AttributeChanged;
use mcrs_minecraft_engine_player_state::OwnAttributesSet;
use mcrs_minecraft_engine_shared::PlayerTiles;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_replication::SpawnLook;

use crate::Appearance;
use crate::assign_ids::Assigned;
use crate::assign_ids::assign_ids;
use crate::departures::Departures;
use crate::departures::depart;
use crate::hold_unseen::hold_unseen;
use crate::hold_unseen::release_numbered;
use crate::mob_news::MobNews;
use crate::mob_news::take_mob_news;
use crate::network_ids::NetworkIds;
use crate::network_ids::forget_network_id;
use crate::network_ids::remember_network_id;
use crate::publish_entity_data::{
    ids_assigned, publish_entity_data, read_entry_components, read_spawn_entries,
};
use crate::publish_equipment::{
    EquipmentChanges, equipment_changed, note_arrival, note_equipment, note_removal,
    publish_equipment,
};
use crate::publish_mob_attributes::publish_mob_attributes;
use crate::publish_motion::has_motion_work;
use crate::publish_motion::publish_motion;

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityMotionReplicationPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MotionPublish;

impl Plugin for EntityMotionReplicationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EntityDataPlugin>() {
            app.add_plugins(EntityDataPlugin);
        }
        app.register_required_components_with::<Still, Appearance>(|| Appearance {
            look: SpawnLook::Custom { data: 0 },
        });
        app.init_resource::<Assigned>();
        app.init_resource::<BirthClock>();
        app.init_resource::<Departures>();
        app.init_resource::<EquipmentChanges>();
        app.init_resource::<MobNews>();
        app.init_resource::<NetworkIds>();
        app.add_message::<MobSpawned>();
        app.add_message::<MobSwung>();
        app.init_resource::<TileEvents>();
        app.add_message::<AttributeChanged>();
        app.add_message::<Damaged>();
        app.add_observer(hold_unseen);
        app.add_observer(release_numbered);
        app.add_observer(depart);
        app.add_observer(remember_network_id);
        app.add_observer(forget_network_id);
        app.add_observer(note_equipment);
        app.add_observer(note_removal);
        app.add_observer(note_arrival);
        app.add_systems(
            FixedPostUpdate,
            publish_equipment
                .run_if(equipment_changed)
                .after(PlayerTiles),
        );
        app.configure_sets(
            FixedUpdate,
            MotionPublish.in_set(TickSet::Project).after(MobPublish),
        );
        app.configure_sets(FixedUpdate, OwnAttributesSet.before(MobPublish));
        app.configure_sets(FixedUpdate, MobPublish.after(DamageSet::Clamp));
        app.add_systems(
            FixedUpdate,
            assign_ids
                .run_if(resource_exists::<CellEntityIds>)
                .in_set(MotionRelease),
        );
        app.add_systems(
            FixedUpdate,
            take_mob_news
                .run_if(
                    on_message::<MobSpawned>
                        .or_else(on_message::<MobSwung>)
                        .or_else(on_message::<Damaged>),
                )
                .in_set(MobPublish),
        );
        app.add_systems(
            FixedUpdate,
            (
                (
                    QueryParamBuilder::new(read_entry_components),
                    ParamBuilder,
                    ParamBuilder,
                    ParamBuilder,
                )
                    .build_system(publish_entity_data)
                    .run_if(entries_changed),
                (
                    QueryParamBuilder::new(read_entry_components),
                    ParamBuilder,
                    ParamBuilder,
                )
                    .build_system(read_spawn_entries)
                    .run_if(ids_assigned),
                publish_motion.run_if(has_motion_work),
                publish_mob_attributes.run_if(on_message::<AttributeChanged>),
            )
                .chain()
                .in_set(MotionPublish),
        );
    }
}
