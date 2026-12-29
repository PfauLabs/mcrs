use core::marker::PhantomData;

use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedPreUpdate;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_engine_entity_motion_state::MotionEffects;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_player_state::PlayerMotionSet;
use mcrs_minecraft_engine_tick::TickSet;

use crate::BlockSource;
use crate::CrowdCandidates;
use crate::Crowding;
use crate::Expired;
use crate::LavaCurrent;
use crate::StirredTiles;
use crate::motion_collection::MoverQueues;
use crate::motion_collection::clear_movers;
use crate::motion_collection::collect_movers;
use crate::motion_collection::collect_step_effects;
use crate::motion_collection::movers_listed;
use crate::motion_collection::movers_queued;
use crate::motion_collection::step_effects_pending;
use crate::motion_step::resume_thinking;
use crate::motion_step::sense_player_fluids;
use crate::motion_step::step_server_entities;
use crate::motion_step::step_viewer_entities;
use crate::orb_target::step_orb_targets;
use crate::push_entities::push_entities;

#[derive(Clone, Copy, Debug, Default)]
pub struct MotionPassPlugin;

impl Plugin for MotionPassPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StirredTiles>();
        app.init_resource::<LavaCurrent>();
        app.init_resource::<Movers>();
        app.init_resource::<MoverQueues>();
        app.add_observer(resume_thinking);
        app.init_resource::<CrowdCandidates>();
        app.init_resource::<Expired>();
        app.configure_sets(
            FixedUpdate,
            (
                MotionPass.in_set(TickSet::Simulate),
                (MotionRelease, MotionSteps, MotionEffects)
                    .chain()
                    .in_set(MotionPass),
            ),
        );
        app.add_systems(
            FixedUpdate,
            (
                step_orb_targets.in_set(MotionPass).before(MotionRelease),
                collect_movers
                    .run_if(movers_queued)
                    .in_set(MotionPass)
                    .after(MotionSteps)
                    .before(MotionEffects),
                collect_step_effects
                    .run_if(step_effects_pending)
                    .in_set(MotionEffects),
            ),
        );
        app.add_systems(FixedFirst, clear_movers.run_if(movers_listed));
    }
}

pub struct ServerMotionPlugin<S>(PhantomData<fn() -> S>);

impl<S> Default for ServerMotionPlugin<S> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<S: BlockSource + 'static> Plugin for ServerMotionPlugin<S> {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MotionPassPlugin>() {
            app.add_plugins(MotionPassPlugin);
        }
        app.init_resource::<Crowding>();
        app.add_systems(
            FixedPreUpdate,
            sense_player_fluids::<S>.before(PlayerMotionSet::OrderRequests),
        );
        app.add_systems(
            FixedUpdate,
            (push_entities::<S>, step_server_entities::<S>)
                .chain()
                .in_set(MotionSteps),
        );
    }
}

pub struct ViewerMotionPlugin<S>(PhantomData<fn() -> S>);

impl<S> Default for ViewerMotionPlugin<S> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<S: BlockSource + 'static> Plugin for ViewerMotionPlugin<S> {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MotionPassPlugin>() {
            app.add_plugins(MotionPassPlugin);
        }
        app.add_systems(FixedUpdate, step_viewer_entities::<S>.in_set(MotionSteps));
    }
}
