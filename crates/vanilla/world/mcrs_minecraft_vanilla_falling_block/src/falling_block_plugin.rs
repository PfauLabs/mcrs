use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_app::PreUpdate;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::ScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::schedule::common_conditions::resource_exists;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Res;
use bevy_ecs::system::ScheduleSystem;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Versioned;
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_bus::ColumnChange;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_registries::RegistryVersion;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_falling_block::PackConcretePairs;
use mcrs_minecraft_falling_block::Settings;
use mcrs_minecraft_item::Items;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::Falling;
use crate::Landed;
use crate::PendingFall;
use crate::apply_landings::apply_landings;
use crate::begin_falls::begin_falls;
use crate::begin_ticks::begin_ticks;
use crate::decide_falls::decide_falls;
use crate::fall_request::FallRequest;
use crate::fall_request::propose_falls;
use crate::falling_block_rules::FallingBlockRules;
use crate::falling_block_rules::bake_rules;

#[derive(Clone, Debug, Default)]
pub struct FallingBlockPlugin {
    pub settings: Settings,
    pub concrete_pairs: Vec<PackConcretePairs>,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FallingBlockSet {
    StartReview,
    LandingReview,
}

#[derive(Clone, Debug, Default)]
pub struct SharedFallingBlockRulesPlugin {
    pub settings: Settings,
    pub concrete_pairs: Vec<PackConcretePairs>,
}

impl Plugin for SharedFallingBlockRulesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            bake_falling_block_rules(self.settings, self.concrete_pairs.clone()),
        );
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Versioned<FallingBlockRules>>();
    }
}

fn bake_falling_block_rules(
    settings: Settings,
    concrete_pairs: Vec<PackConcretePairs>,
) -> ScheduleConfigs<ScheduleSystem> {
    let bake = move |mut commands: Commands,
                     blocks: Res<Blocks>,
                     items: Res<Items>,
                     registries: Res<CurrentRegistries>,
                     version: RegistryVersion,
                     current: Option<Res<Versioned<FallingBlockRules>>>| {
        if version.is_current(current.as_deref()) {
            return;
        }
        match bake_rules(settings, &concrete_pairs, &blocks, &items, &registries) {
            Some(rules) => commands.insert_resource(version.stamp(rules)),
            None => commands.remove_resource::<Versioned<FallingBlockRules>>(),
        }
    };
    bake.run_if(resource_exists::<Blocks>)
        .run_if(resource_exists::<Items>)
        .run_if(resource_exists_and_changed::<CurrentRegistries>)
}

impl Plugin for FallingBlockPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<FallRequest>()
            .add_message::<BlockSetRequest>()
            .add_message::<ColumnChange>()
            .configure_sets(
                FixedUpdate,
                (
                    FallingBlockSet::StartReview
                        .in_set(TickSet::Simulate)
                        .before(MotionPass),
                    FallingBlockSet::LandingReview
                        .in_set(TickSet::Simulate)
                        .after(MotionPass),
                ),
            )
            .add_systems(
                FixedUpdate,
                bake_falling_block_rules(self.settings, self.concrete_pairs.clone())
                    .in_set(TickSet::DomainInput),
            )
            .add_systems(
                FixedUpdate,
                (
                    propose_falls
                        .before(FallingBlockSet::StartReview)
                        .run_if(on_message::<FallRequest>),
                    begin_falls
                        .after(FallingBlockSet::StartReview)
                        .run_if(any_with_component::<PendingFall>),
                    begin_ticks.run_if(any_with_component::<Falling>),
                )
                    .chain()
                    .in_set(TickSet::Simulate)
                    .before(MotionPass)
                    .run_if(resource_exists::<Versioned<FallingBlockRules>>),
            )
            .add_systems(
                FixedUpdate,
                (
                    decide_falls
                        .before(FallingBlockSet::LandingReview)
                        .run_if(any_with_component::<Falling>),
                    apply_landings
                        .after(FallingBlockSet::LandingReview)
                        .run_if(any_with_component::<Landed>),
                )
                    .in_set(TickSet::Simulate)
                    .after(MotionPass)
                    .run_if(resource_exists::<Versioned<FallingBlockRules>>),
            );
    }
}
