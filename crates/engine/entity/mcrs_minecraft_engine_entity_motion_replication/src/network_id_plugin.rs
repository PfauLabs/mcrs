use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::query::Or;
use bevy_ecs::query::With;
use bevy_ecs::query::Without;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::any_match_filter;
use mcrs_minecraft_engine_dimension::{EntityIdCounter, EntityIndex};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_motion_state::MotionRelease;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_tick::TickSet;

use crate::Appearance;
use crate::assign_ids::assign_ids;
use crate::network_ids::NetworkIds;
use crate::network_ids::forget_network_id;
use crate::network_ids::remember_network_id;

type Shown = Or<(With<Appearance>, With<Mob>)>;
type Unnumbered<F> = (F, Without<MotionId>);

#[derive(Clone, Copy, Debug, Default)]
pub struct NetworkIdPlugin;

impl Plugin for NetworkIdPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EntityIdCounter>();
        app.init_resource::<EntityIndex>();
        app.init_resource::<NetworkIds>();
        app.add_observer(remember_network_id);
        app.add_observer(forget_network_id);
        app.add_systems(
            FixedUpdate,
            (
                assign_ids::<With<Mob>>
                    .run_if(any_match_filter::<Unnumbered<With<Mob>>>)
                    .in_set(TickSet::DomainInput),
                assign_ids::<Shown>
                    .run_if(any_match_filter::<Unnumbered<Shown>>)
                    .in_set(MotionRelease),
            ),
        );
    }
}
