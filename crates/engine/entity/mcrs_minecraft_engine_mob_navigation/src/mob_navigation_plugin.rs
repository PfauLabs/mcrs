use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_match_filter;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::EntityIndexPlugin;
use mcrs_minecraft_engine_entity_motion::orientation_state;
use mcrs_minecraft_engine_health::HealthSet;
use mcrs_minecraft_engine_player_state::EntityTeleported;
use mcrs_minecraft_engine_tick::GameTickSystems;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_tick::tick_runs_normally;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_mob_control::ShapeChanges;
use mcrs_minecraft_motion_state::{
    BodyRotation, MoveInput, OrientationState, Steering, Transform, WantedRotation,
};

use crate::MobSet;
use crate::PathBudget;
use crate::navigate_mobs::decay_steering;
use crate::navigate_mobs::navigate_mobs;
use crate::path_order_request::check_path_orders;
use crate::path_order_request::path_orders_observed;
use crate::path_query::Unanswered;
use crate::path_query::answer_path_queries;
use crate::search_paths::search_paths;
use crate::search_queue::SearchQueue;
use crate::search_queue::searches_wait;
use crate::shape_changes::collect_shape_changes;
use crate::shape_changes::forget_shape_changes;
use crate::shape_changes::shapes_changed;

#[derive(Clone, Copy, Debug)]
pub struct MobNavigationPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct MobTick;

impl Plugin for MobNavigationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EntityIndexPlugin>() {
            app.add_plugins(EntityIndexPlugin);
        }
        app.init_resource::<PathBudget>();
        app.init_resource::<WorldDifficulty>();
        app.init_resource::<SearchQueue>();
        app.init_resource::<ShapeChanges>();
        app.add_message::<BlockPlaced>();
        app.add_observer(steer_navigated_mob);
        app.add_observer(release_mob);
        app.add_observer(stop_teleported_mob);
        app.configure_sets(
            FixedUpdate,
            (
                MobTick
                    .in_set(TickSet::Decide)
                    .after(HealthSet::Count)
                    .run_if(resource_exists::<Baked<Tables>>)
                    .run_if(tick_runs_normally)
                    .in_set(GameTickSystems),
                (
                    MobSet::Think,
                    MobSet::Alert,
                    MobSet::Order,
                    MobSet::Override,
                    MobSet::Walk,
                )
                    .chain()
                    .in_set(MobTick),
            ),
        )
        .add_systems(
            FixedUpdate,
            (
                collect_shape_changes
                    .run_if(on_message::<BlockPlaced>)
                    .in_set(TickSet::DomainInput),
                decay_steering.in_set(MobTick).before(MobSet::Think),
                check_path_orders
                    .run_if(path_orders_observed)
                    .in_set(MobTick)
                    .after(MobSet::Override)
                    .before(MobSet::Walk),
                (
                    navigate_mobs.run_if(resource_exists::<GameTime>),
                    answer_path_queries.run_if(
                        resource_exists::<GameTime>.and_then(any_match_filter::<Unanswered>),
                    ),
                    (
                        search_paths.run_if(searches_wait),
                        forget_shape_changes.run_if(shapes_changed),
                    ),
                )
                    .chain_ignore_deferred()
                    .in_set(MobSet::Walk),
            ),
        );
    }
}

fn steer_navigated_mob(add: On<Add<Navigation>>, mut commands: Commands) {
    commands
        .entity(add.event().entity)
        .queue(|mut mob: EntityWorldMut| {
            let wanted = mob
                .get::<Transform>()
                .map(|transform| {
                    let look = transform.rotation;
                    WantedRotation::from(mob.get::<BodyRotation>().map_or_else(
                        || OrientationState::facing(look.yaw(), look.pitch()),
                        |body| orientation_state(transform, body),
                    ))
                })
                .unwrap_or_default();
            mob.insert_if_new(Steering {
                wanted,
                ..Steering::default()
            });
        });
}

fn release_mob(
    remove: On<Remove<Navigation>>,
    mut steerings: Query<&mut Steering>,
    mut commands: Commands,
) {
    let mob = remove.event().entity;
    if let Ok(mut steering) = steerings.get_mut(mob) {
        let released = Steering {
            input: MoveInput::default(),
            jump: false,
            ..*steering
        };
        steering.set_if_neq(released);
    }
    commands.entity(mob).try_remove::<(MobControl, PathWalk)>();
}

fn stop_teleported_mob(teleported: On<EntityTeleported>, mut mobs: Query<&mut Navigation>) {
    if let Ok(mut navigation) = mobs.get_mut(teleported.event().entity) {
        navigation.stop();
    }
}
