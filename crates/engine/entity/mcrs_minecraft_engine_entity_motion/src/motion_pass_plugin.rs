use core::marker::PhantomData;

use bevy_app::App;
use bevy_app::FixedFirst;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_app::Update;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::not;
use bevy_ecs::system::IntoSystem;
use mcrs_minecraft_body_grid::BodyGrid;
use mcrs_minecraft_body_grid::BodyGridRequest;
use mcrs_minecraft_engine_block_update::BlockPlaceRequest;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_entity_motion_state::BodySet;
use mcrs_minecraft_engine_entity_motion_state::MotionEffects;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_entity_motion_state::MotionSteps;
use mcrs_minecraft_engine_entity_motion_state::Movers;
use mcrs_minecraft_engine_tick::CommandSettle;
use mcrs_minecraft_engine_tick::SettleSet;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_engine_tick::messages_pending;

use crate::BlockSource;
use crate::CrowdCandidates;
use crate::Crowding;
use crate::Expired;
use crate::Gait;
use crate::LavaCurrent;
use crate::PendingBodies;
use crate::StirredTiles;
use crate::block_contacts::collect_block_contacts;
use crate::block_contacts::contacts_pending;
use crate::body_grid_rebuild::RebuildParts;
use crate::body_grid_rebuild::grid_held;
use crate::body_grid_rebuild::grid_read;
use crate::body_grid_rebuild::rebuild_body_grid;
use crate::body_grid_rebuild::release_body_grid;
use crate::body_requests::CallPoint;
use crate::body_requests::apply_body_requests;
use crate::body_requests::bodies_pending;
use crate::body_requests::clear_movers;
use crate::body_requests::clear_pending_bodies;
use crate::body_requests::movers_listed;
use crate::motion_collection::MoverQueues;
use crate::motion_collection::collect_movers;
use crate::motion_collection::collect_step_effects;
use crate::motion_collection::movers_queued;
use crate::motion_collection::step_effects_pending;
use crate::motion_step::step_player_climb;
use crate::motion_step::step_server_bodies;
use crate::motion_step::step_viewer_bodies;
use crate::orb_interpolation::step_orb_interpolations;

#[derive(Clone, Copy, Debug, Default)]
pub struct MotionPassPlugin;

impl Plugin for MotionPassPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, Gait>();
        app.init_resource::<StirredTiles>();
        app.init_resource::<Movers>();
        app.init_resource::<MoverQueues>();
        app.init_resource::<BodyGrid>();
        app.init_resource::<RebuildParts>();
        app.init_resource::<CrowdCandidates>();
        app.init_resource::<Expired>();
        app.add_message::<BodyRequest>();
        app.add_message::<BlockPlaceRequest>();
        app.add_message::<BodyGridRequest>();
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
                (
                    rebuild_body_grid.run_if(grid_read),
                    release_body_grid.run_if(grid_held).run_if(not(grid_read)),
                )
                    .chain()
                    .in_set(MotionPass)
                    .after(MotionRelease)
                    .before(MotionSteps),
                (
                    collect_movers.run_if(movers_queued),
                    collect_step_effects.run_if(step_effects_pending),
                    collect_block_contacts.run_if(contacts_pending),
                )
                    .in_set(MotionEffects),
            ),
        );
        add_body_requests(app);
    }
}

fn add_body_requests(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        (
            BodySet::PacketRequests
                .after(TickSet::ClientInput)
                .before(TickSet::Simulate)
                .after(DamageSet::PacketReport)
                .before(DamageSet::Count)
                .before(MotionPass),
            BodySet::Requests
                .in_set(TickSet::WorldWrite)
                .after(DamageSet::Report)
                .after(MotionPass),
        ),
    );
    app.add_systems(
        FixedUpdate,
        (
            apply_body_requests
                .with_input(CallPoint::Earlier)
                .run_if(messages_pending::<BodyRequest>)
                .in_set(BodySet::PacketRequests),
            apply_body_requests
                .with_input(CallPoint::Last)
                .run_if(messages_pending::<BodyRequest>)
                .in_set(BodySet::Requests),
        ),
    );
    app.add_systems(FixedFirst, clear_movers.run_if(movers_listed));
    app.configure_sets(
        CommandSettle,
        BodySet::PacketRequests.in_set(SettleSet::Body),
    );
    app.add_systems(
        CommandSettle,
        apply_body_requests
            .with_input(CallPoint::Earlier)
            .run_if(messages_pending::<BodyRequest>)
            .in_set(BodySet::PacketRequests),
    );
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BodyRequestPlugin;

impl Plugin for BodyRequestPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Movers>();
        app.init_resource::<PendingBodies>();
        app.add_message::<BodyRequest>();
        app.add_systems(
            Update,
            (
                apply_body_requests
                    .with_input(CallPoint::Last)
                    .run_if(messages_pending::<BodyRequest>),
                clear_pending_bodies.run_if(bodies_pending),
            )
                .chain()
                .in_set(BodySet::ReceivedRequests),
        );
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
        app.init_resource::<LavaCurrent>();
        app.add_systems(
            FixedUpdate,
            (
                step_player_climb::<S>
                    .run_if(grid_read)
                    .in_set(MotionPass)
                    .after(MotionRelease)
                    .before(rebuild_body_grid),
                step_server_bodies::<S>.in_set(MotionSteps),
            ),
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
        app.add_systems(
            FixedUpdate,
            (
                step_orb_interpolations
                    .in_set(MotionPass)
                    .before(MotionRelease),
                step_viewer_bodies::<S>.in_set(MotionSteps),
            ),
        );
    }
}
