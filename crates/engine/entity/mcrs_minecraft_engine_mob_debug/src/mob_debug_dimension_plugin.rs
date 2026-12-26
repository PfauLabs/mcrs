use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::not;
use bevy_ecs::schedule::common_conditions::resource_changed;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::system::Commands;
use mcrs_minecraft_engine_debug::DebugListeners;
use mcrs_minecraft_engine_debug::DebugSet;
use mcrs_minecraft_engine_debug::hears_goals;
use mcrs_minecraft_engine_debug::hears_paths;
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_mob_navigation::SearchTraces;

use crate::show_goals::attach_goals;
use crate::show_goals::hide_goals;
use crate::show_goals::release_goals;
use crate::show_goals::show_goals;
use crate::show_paths::attach_paths;
use crate::show_paths::hide_paths;
use crate::show_paths::release_path;
use crate::show_paths::show_paths;

#[derive(Clone)]
pub(crate) struct MobDebugDimensionPlugin;

impl Plugin for MobDebugDimensionPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(release_path);
        app.add_observer(release_goals);
        app.configure_sets(FixedUpdate, DebugSet::Listen.before(MobSet::Think));
        app.add_systems(
            FixedUpdate,
            (
                (
                    open_traces.run_if(hears_paths.and_then(not(resource_exists::<SearchTraces>))),
                    close_traces.run_if(not(hears_paths).and_then(resource_exists::<SearchTraces>)),
                )
                    .after(DebugSet::Listen)
                    .before(MobSet::Think),
                (
                    attach_paths.run_if(hears_paths),
                    show_paths.run_if(hears_paths.and_then(resource_exists::<SearchTraces>)),
                    hide_paths
                        .run_if(not(hears_paths).and_then(resource_changed::<DebugListeners>)),
                    attach_goals.run_if(hears_goals),
                    show_goals.run_if(hears_goals),
                    hide_goals
                        .run_if(not(hears_goals).and_then(resource_changed::<DebugListeners>)),
                )
                    .chain()
                    .in_set(DebugSet::Write),
            ),
        );
    }
}

fn open_traces(mut commands: Commands) {
    commands.init_resource::<SearchTraces>();
}

fn close_traces(mut commands: Commands) {
    commands.remove_resource::<SearchTraces>();
}
