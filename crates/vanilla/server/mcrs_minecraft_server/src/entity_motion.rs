use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::SubApp;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_mob::SharedPhysicsTablesPlugin;
use mcrs_minecraft_engine_mob_effect::MobEffectSet;
use mcrs_minecraft_engine_physics::EntityMotionPlugin;
use mcrs_minecraft_engine_physics::EntityPhysicsPlugin;
use mcrs_minecraft_engine_player::PoseSystems;
use mcrs_minecraft_engine_tick::{GameTickSystems, tick_runs_normally};
use mcrs_minecraft_engine_world::DimensionBuild;
use mcrs_minecraft_vanilla_item_entity::ItemEntitySet;

pub(crate) fn share_physics_tables(app: &mut App) {
    if !app.is_plugin_added::<SharedPhysicsTablesPlugin>() {
        app.add_plugins(SharedPhysicsTablesPlugin);
    }
}

pub(crate) fn add_entity_motion(sub_app: &mut SubApp) {
    if !sub_app.is_plugin_added::<EntityMotionPlugin>() {
        sub_app.add_plugins(EntityMotionPlugin);
    }
    if !sub_app.is_plugin_added::<EntityMotionReplicationPlugin>() {
        sub_app.add_plugins(EntityMotionReplicationPlugin);
    }
}

pub(crate) fn build_dimension_mobs(_: &World, _: &DimensionBuild<'_>, sub_app: &mut SubApp) {
    if !sub_app.is_plugin_added::<EntityPhysicsPlugin>() {
        sub_app.add_plugins(EntityPhysicsPlugin);
    }
    add_entity_motion(sub_app);
    sub_app.configure_sets(
        FixedUpdate,
        (
            BlockSimulationSet.before(MobEffectSet::Write),
            MobEffectSet::Project.before(PoseSystems::Publish),
        ),
    );
    sub_app.configure_sets(
        FixedUpdate,
        (MotionSteps, ItemEntitySet)
            .distributive_run_if(tick_runs_normally)
            .in_set(GameTickSystems),
    );
}
