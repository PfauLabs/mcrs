use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::any_with_component;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_damage::{DamageSet, Damaged, PendingHits};
use mcrs_minecraft_engine_entity_data::EntityDataAppExt;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, MotionPass, MotionSteps};
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_projectile::{ProjectilePlugin, ProjectileSet};
use mcrs_minecraft_engine_tick::{BirthClock, GameTickSystems};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity_data_index::ARROW_IN_GROUND;

use crate::strike::{Strikes, has_strikes, settle_strikes, strike_entity};
use crate::stuck::{InGround, Stuck, release_arrows, stick_in_block};

#[derive(Clone, Copy, Debug, Default)]
pub struct ArrowPlugin;

impl Plugin for ArrowPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ProjectilePlugin>() {
            app.add_plugins(ProjectilePlugin);
        }
        app.entity_data(&[EntityType::Arrow])
            .entry::<InGround>(ARROW_IN_GROUND);
        app.init_resource::<PendingHits>()
            .init_resource::<BirthClock>()
            .init_resource::<Strikes>()
            .add_message::<Damaged>()
            .add_message::<BodyRequest>()
            .add_message::<OutboundPlayerPacket>()
            .add_message::<PlayerSignal>()
            .add_observer(strike_entity)
            .add_observer(stick_in_block)
            .add_systems(
                FixedUpdate,
                (
                    release_arrows
                        .run_if(any_with_component::<Stuck>)
                        .in_set(MotionPass)
                        .in_set(GameTickSystems)
                        .after(MotionSteps)
                        .before(ProjectileSet),
                    settle_strikes.run_if(has_strikes).in_set(DamageSet::Report),
                ),
            );
    }
}
