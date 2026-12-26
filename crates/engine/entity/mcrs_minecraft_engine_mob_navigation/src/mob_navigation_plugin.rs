use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity_motion::Orientation;
use mcrs_minecraft_engine_tick::GameTickSystems;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_tick::tick_runs_normally;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_motion_state::MoveInput;
use mcrs_minecraft_motion_state::Steering;
use mcrs_minecraft_motion_state::WantedRotation;
use mcrs_minecraft_pathfind::PathTypeTable;

use crate::MobSet;
use crate::PathBudget;
use crate::entity_index::EntityIndex;
use crate::entity_index::forget_entity;
use crate::entity_index::index_entity;
use crate::navigate_mobs::decay_steering;
use crate::navigate_mobs::navigate_mobs;
use crate::path_types::build_path_types;
use crate::search_paths::search_paths;
use crate::search_queue::SearchQueue;
use crate::search_queue::searches_wait;
use crate::shape_changes::ShapeChanges;
use crate::shape_changes::collect_shape_changes;
use crate::shape_changes::forget_shape_changes;
use crate::shape_changes::shapes_changed;

#[derive(Clone, Copy, Debug)]
pub struct MobNavigationPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct MobTick;

impl Plugin for MobNavigationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PathBudget>();
        app.init_resource::<SearchQueue>();
        app.init_resource::<ShapeChanges>();
        app.add_message::<BlockPlaced>();
        app.init_resource::<EntityIndex>();
        app.add_observer(index_entity);
        app.add_observer(forget_entity);
        app.add_observer(steer_navigated_mob);
        app.add_observer(release_mob);
        app.configure_sets(
            FixedUpdate,
            (
                MobTick
                    .after(TickSet::ClientInput)
                    .after(DamageSet::Count)
                    .before(TickSet::Simulate)
                    .run_if(resource_exists::<Baked<Tables>>)
                    .run_if(resource_exists::<PathTypeTable>)
                    .run_if(tick_runs_normally)
                    .in_set(GameTickSystems),
                (MobSet::Think, MobSet::Order, MobSet::Override, MobSet::Walk)
                    .chain()
                    .in_set(MobTick),
            ),
        )
        .add_systems(
            FixedUpdate,
            (
                build_path_types
                    .run_if(resource_exists_and_changed::<Baked<Tables>>)
                    .after(TickSet::ClientInput)
                    .before(MobTick),
                collect_shape_changes
                    .run_if(on_message::<BlockPlaced>)
                    .in_set(TickSet::DomainInput),
                (
                    decay_steering,
                    navigate_mobs.run_if(resource_exists::<GameTime>),
                    (
                        search_paths.run_if(searches_wait),
                        forget_shape_changes.run_if(shapes_changed),
                    ),
                )
                    .chain()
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
                .get::<Orientation>()
                .map(|orientation| WantedRotation::from(*orientation.state()))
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
