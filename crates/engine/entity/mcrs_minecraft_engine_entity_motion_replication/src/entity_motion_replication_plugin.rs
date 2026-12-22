use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use mcrs_minecraft_engine_damage::{DamageSet, Damaged};
use mcrs_minecraft_engine_dimension::CellEntityIds;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_mob::MobPublish;
use mcrs_minecraft_engine_mob::MobSpawned;
use mcrs_minecraft_engine_mob::MobSwung;
use mcrs_minecraft_engine_mob_attributes::{AttributeChanged, AttributeEdits};
use mcrs_minecraft_engine_player_state::OwnAttributesSet;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};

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
use crate::publish_mob_attributes::publish_mob_attributes;
use crate::publish_motion::has_motion_work;
use crate::publish_motion::publish_motion;

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityMotionReplicationPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MotionPublish;

impl Plugin for EntityMotionReplicationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Assigned>();
        app.init_resource::<BirthClock>();
        app.init_resource::<Departures>();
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
        app.configure_sets(
            FixedUpdate,
            MotionPublish.in_set(TickSet::Project).after(MobPublish),
        );
        app.configure_sets(FixedUpdate, OwnAttributesSet.before(MobPublish));
        app.configure_sets(
            FixedUpdate,
            MobPublish.after(AttributeEdits).after(DamageSet::Clamp),
        );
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
                publish_motion.run_if(has_motion_work),
                publish_mob_attributes.run_if(on_message::<AttributeChanged>),
            )
                .chain()
                .in_set(MotionPublish),
        );
    }
}
