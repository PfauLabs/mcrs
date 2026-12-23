use bevy_app::{App, FixedUpdate, Plugin, SubApp};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders};
use mcrs_minecraft_vanilla_experience::{ExperiencePlugin, ExperienceSet};
use mcrs_minecraft_vanilla_falling_block::FallingBlockSet;
use mcrs_minecraft_vanilla_item_entity::ItemEntitySet;

use crate::entity_motion::add_entity_motion;

pub struct VanillaExperiencePlugin;

impl Plugin for VanillaExperiencePlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(build_dimension_experience);
    }
}

fn build_dimension_experience(_: &World, _: &DimensionBuild<'_>, sub_app: &mut SubApp) {
    add_entity_motion(sub_app);
    sub_app.add_plugins(ExperiencePlugin);
    sub_app.configure_sets(
        FixedUpdate,
        ExperienceSet::Simulate
            .after(FallingBlockSet::LandingReview)
            .after(ItemEntitySet),
    );
}
