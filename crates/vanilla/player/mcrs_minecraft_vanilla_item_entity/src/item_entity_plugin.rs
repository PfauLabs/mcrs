use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_engine_block_update::BlockDropsRolled;
use mcrs_minecraft_engine_entity::EntityIndexPlugin;
use mcrs_minecraft_engine_entity_motion_replication::MotionPublish;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_mob::MobPublish;
use mcrs_minecraft_engine_section::SectionMembershipSet;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_vanilla_item_launch::ItemSpawnRequest;
use mcrs_minecraft_vanilla_item_launch::LaunchSequence;

use crate::PickedUp;
use crate::block_drops::release_block_drops;
use crate::collect_items::Claimed;
use crate::collect_items::collect_items;
use crate::merge_items::MergePairs;
use crate::merge_items::Merged;
use crate::merge_items::any_pairs;
use crate::merge_items::merge_items;
use crate::merge_items::merge_pairs;
use crate::publish_items::Released;
use crate::publish_items::Takes;
use crate::publish_items::correct_spawn_counts;
use crate::publish_items::publish_stacks;
use crate::publish_items::publish_takes;
use crate::publish_items::takes_pending;
use crate::release_motion::forget_item_values;
use crate::release_motion::release_motion;
use crate::spawn_motions::spawn_motions;
use crate::spawn_requested::spawn_requested;
use crate::step_items::Stepped;
use crate::step_items::age_items;
use crate::step_items::any_stepped;
use crate::step_items::step_items;

#[derive(Clone, Copy, Debug, Default)]
pub struct ItemEntityPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemEntitySet;

impl Plugin for ItemEntityPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EntityIndexPlugin>() {
            app.add_plugins(EntityIndexPlugin);
        }
        app.init_resource::<Stepped>()
            .init_resource::<Released>()
            .init_resource::<Takes>()
            .init_resource::<TileEvents>()
            .init_resource::<Claimed>()
            .init_resource::<Merged>()
            .init_resource::<MergePairs>()
            .init_resource::<LaunchSequence>()
            .add_message::<PickedUp>()
            .add_message::<ItemSpawnRequest>()
            .configure_sets(
                FixedUpdate,
                ItemEntitySet
                    .in_set(TickSet::Simulate)
                    .after(MotionPass)
                    .after(SectionMembershipSet::AfterPass),
            )
            .add_systems(
                FixedUpdate,
                (
                    step_items.run_if(any_with_component::<ItemEntity>.or_else(any_stepped)),
                    merge_items.run_if(any_stepped),
                    merge_pairs.run_if(any_pairs),
                    age_items,
                    collect_items.run_if(any_stepped),
                )
                    .chain_ignore_deferred()
                    .in_set(ItemEntitySet),
            )
            .add_message::<BlockDropsRolled>()
            .add_systems(
                FixedUpdate,
                (
                    release_block_drops.run_if(on_message::<BlockDropsRolled>),
                    spawn_requested.run_if(on_message::<ItemSpawnRequest>),
                )
                    .chain_ignore_deferred()
                    .in_set(TickSet::Decide),
            )
            .add_systems(
                FixedUpdate,
                spawn_motions.in_set(TickSet::Simulate).before(MotionPass),
            )
            .add_systems(
                FixedUpdate,
                (
                    publish_takes.run_if(on_message::<PickedUp>.or_else(takes_pending)),
                    correct_spawn_counts,
                )
                    .in_set(MobPublish)
                    .ambiguous_with(MobPublish),
            )
            .add_systems(
                FixedUpdate,
                publish_stacks.in_set(TickSet::Project).after(MotionPublish),
            )
            .add_observer(release_motion)
            .add_observer(forget_item_values);
    }
}
