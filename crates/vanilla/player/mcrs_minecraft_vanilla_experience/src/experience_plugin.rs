use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemSet};
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_damage::{DamageSet, Died};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::EntityDataAppExt;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_player::PoseSystems;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_engine_tick::{TickSet, tick_runs_normally};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_player_holders::EnchantmentEffectsPlugin;

use crate::collect_orbs::{collect_orbs, tick_take_delays};
use crate::drops::{drop_block_experience, drop_player_experience};
use crate::orb::{
    ExperienceAward, ExperienceDirty, ExperienceOrb, ExperienceOrbValue, ExperienceSpawnRequest,
    ExperienceTakeDelay, ORB_VALUE_DATA_INDEX,
};
use crate::send_experience::{
    apply_experience_awards, init_xp_seed, mark_respawn_dirty, send_experience,
};
use crate::spawn_orbs::{assign_orb_merge_groups, spawn_experience_orbs};
use crate::step_orbs::{attract_orbs, expire_orphan_orbs, tick_and_merge_orbs};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExperienceSet {
    Simulate,
    Project,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ExperiencePlugin;

impl Plugin for ExperiencePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EnchantmentEffectsPlugin>() {
            app.add_plugins(EnchantmentEffectsPlugin);
        }
        if let Err(error) = app.try_register_required_components::<Player, ExperienceTakeDelay>() {
            tracing::error!("a player does not require its experience take delay: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, ExperienceDirty>() {
            tracing::error!("a player does not require its experience dirty flag: {error}");
        }
        app.entity_data(&[EntityType::ExperienceOrb])
            .entry::<ExperienceOrbValue>(ORB_VALUE_DATA_INDEX);
        app.init_resource::<TileEvents>()
            .add_message::<BlockBroken>()
            .add_message::<Died>()
            .add_message::<ExperienceSpawnRequest>()
            .add_message::<ExperienceAward>()
            .add_observer(mark_respawn_dirty)
            .configure_sets(
                FixedUpdate,
                (
                    ExperienceSet::Simulate
                        .in_set(TickSet::Simulate)
                        .after(MotionPass),
                    ExperienceSet::Project
                        .in_set(TickSet::Project)
                        .after(DamageSet::Report)
                        .after(DamageSet::Clamp)
                        .before(PoseSystems::Publish),
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    drop_block_experience.run_if(on_message::<BlockBroken>),
                    spawn_experience_orbs.run_if(on_message::<ExperienceSpawnRequest>),
                    attract_orbs
                        .run_if(tick_runs_normally)
                        .run_if(any_with_component::<ExperienceOrb>)
                        .after(PoseSystems::Select),
                )
                    .chain()
                    .in_set(TickSet::Simulate)
                    .before(MotionPass),
            )
            .add_systems(
                FixedUpdate,
                (
                    assign_orb_merge_groups,
                    tick_and_merge_orbs.run_if(any_with_component::<ExperienceOrb>),
                    expire_orphan_orbs.run_if(any_with_component::<ExperienceOrb>),
                    tick_take_delays,
                    collect_orbs.run_if(any_with_component::<ExperienceOrb>),
                    init_xp_seed,
                    apply_experience_awards.run_if(on_message::<ExperienceAward>),
                )
                    .chain()
                    .in_set(ExperienceSet::Simulate)
                    .after(PoseSystems::Select),
            )
            .add_systems(
                FixedUpdate,
                drop_player_experience
                    .run_if(on_message::<Died>)
                    .in_set(DamageSet::Report),
            )
            .add_systems(FixedUpdate, send_experience.in_set(ExperienceSet::Project));
    }
}
