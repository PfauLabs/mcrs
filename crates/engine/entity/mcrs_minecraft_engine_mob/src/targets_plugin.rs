use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::message::MessageReader;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Local;
use bevy_ecs::system::Query;
use bevy_ecs::world::World;
use mcrs_minecraft_entity_key::EntityUuid;

use crate::AttackTarget;
use crate::AttackTargetChange;
use crate::AttackTargetRequest;
use crate::ExpectedTarget;

#[derive(Clone, Copy, Debug, Default)]
pub struct AttackTargetPlugin;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AttackTargetSet;

impl Plugin for AttackTargetPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<AttackTargetRequest>();
        app.add_systems(
            FixedUpdate,
            apply_target_requests
                .run_if(on_message::<AttackTargetRequest>)
                .in_set(AttackTargetSet),
        );
    }
}

fn apply_target_requests(
    mut requests: MessageReader<AttackTargetRequest>,
    mobs: Query<&EntityUuid>,
    mut sorted: Local<Vec<(EntityUuid, usize, AttackTargetRequest)>>,
    mut commands: Commands,
) {
    sorted.extend(
        requests
            .read()
            .enumerate()
            .filter_map(|(arrival, &request)| {
                Some((*mobs.get(request.mob).ok()?, arrival, request))
            }),
    );
    sorted.sort_unstable_by_key(|(mob, arrival, _)| (*mob, *arrival));
    for (_, _, request) in sorted.drain(..) {
        commands.queue(move |world: &mut World| request.apply(world));
    }
}

impl AttackTargetRequest {
    pub fn apply(self, world: &mut World) {
        let Self {
            mob,
            target,
            expected,
            cause,
        } = self;
        let from = world
            .get::<AttackTarget>(mob)
            .copied()
            .unwrap_or_default()
            .get();
        let outdated = matches!(expected, ExpectedTarget::Stored(stored) if stored != from);
        if from == target || outdated {
            return;
        }
        let mut change = AttackTargetChange {
            mob,
            from,
            to: target,
            cause,
            cancelled: false,
        };
        world.trigger_ref(&mut change);
        if !change.cancelled
            && let Ok(mut mob) = world.get_entity_mut(mob)
        {
            mob.insert(AttackTarget::new(target));
        }
    }
}
