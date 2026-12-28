use bevy_app::FixedUpdate;
use bevy_app::SubApp;
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_entity_motion::LavaCurrent;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_mob_effect::MobEffectSet;
use mcrs_minecraft_engine_mob_navigation::MobNavigationPlugin;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_physics::EntityPhysicsPlugin;
use mcrs_minecraft_engine_player::PublishPlayerEntries;
use mcrs_minecraft_engine_tick::{GameTickSystems, tick_runs_normally};
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionSeed, NotInSeed};
use mcrs_minecraft_vanilla_item_entity::ItemEntitySet;

pub(crate) fn add_entity_motion(sub_app: &mut SubApp) {
    if !sub_app.is_plugin_added::<EntityMotionPlugin>() {
        sub_app.add_plugins(EntityMotionPlugin);
    }
    if !sub_app.is_plugin_added::<EntityMotionReplicationPlugin>() {
        sub_app.add_plugins(EntityMotionReplicationPlugin);
    }
}

pub(crate) fn build_dimension_mobs(
    _: &DimensionSeed,
    build: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    if !sub_app.is_plugin_added::<EntityPhysicsPlugin>() {
        sub_app.add_plugins(EntityPhysicsPlugin);
    }
    if build.has_fast_lava {
        sub_app.insert_resource(LavaCurrent::FAST);
    }
    if !sub_app.is_plugin_added::<MobNavigationPlugin>() {
        sub_app.add_plugins(MobNavigationPlugin);
    }
    add_entity_motion(sub_app);
    sub_app.configure_sets(
        FixedUpdate,
        (
            BlockSimulationSet.before(MobEffectSet::Write),
            MobEffectSet::Project.before(PublishPlayerEntries),
        ),
    );
    sub_app.configure_sets(
        FixedUpdate,
        (MotionSteps, ItemEntitySet)
            .distributive_run_if(tick_runs_normally)
            .in_set(GameTickSystems),
    );
    Ok(())
}
