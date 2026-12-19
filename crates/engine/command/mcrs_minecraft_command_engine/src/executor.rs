use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{In, With};
use bevy_ecs::system::{Query, ResMut, SystemId};
use bevy_ecs::world::World;
use mcrs_command::{Executor, Failure};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandResult, CommandTargets, Handler, HandlerWorld, Invocation, Modified,
    ModifyResult,
};
use mcrs_minecraft_command_effects::{CommandHandlers, CommandOutbox, ModifierHandlers, Worlds};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, system_message};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_damage::{CommandHits, Health, HealthRequest};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion_state::BodyRequest;
use mcrs_minecraft_engine_player_state::PlayerRequest;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_tick::CommandSettle;
use mcrs_minecraft_text::Text;
use std::mem;

pub(crate) struct Deferred {
    pub(crate) to: Entity,
    pub(crate) stage: usize,
    pub(crate) sources: Vec<SourceState>,
}

pub(crate) struct DimExecutor<'a> {
    pub(crate) world: &'a mut World,
    pub(crate) here: Entity,
    pub(crate) output: PlayerSession,
    pub(crate) deferred: &'a mut Vec<Deferred>,
}

enum Place {
    Here,
    Elsewhere(Entity),
}

impl DimExecutor<'_> {
    fn place(&self, handler: &Handler, source: &SourceState) -> Result<Place, CommandFailure> {
        let runs = self
            .world
            .get_resource::<CommandTargets>()
            .and_then(|targets| targets.dimensions.index_of(source.dimension))
            .is_some();
        if !runs {
            return Err(CommandFailure::failed());
        }
        if handler.world() == HandlerWorld::Any {
            return Ok(Place::Here);
        }
        if source.dimension != self.here {
            return Ok(Place::Elsewhere(source.dimension));
        }
        Ok(Place::Here)
    }

    fn defer(&mut self, to: Entity, stage: usize, source: &SourceState) {
        match self
            .deferred
            .iter_mut()
            .find(|deferred| deferred.to == to && deferred.stage == stage)
        {
            Some(deferred) => deferred.sources.push(source.clone()),
            None => self.deferred.push(Deferred {
                to,
                stage,
                sources: vec![source.clone()],
            }),
        }
    }

    fn invocation(&self, stage: usize, source: &SourceState) -> Invocation {
        Invocation::new(self.output, source.clone(), stage)
    }

    fn call<O: 'static>(
        &mut self,
        invocation: Invocation,
        pick: impl FnOnce(&World) -> Option<SystemId<In<Invocation>, O>>,
    ) -> Option<O> {
        let system = pick(self.world)?;
        let result = self
            .world
            .run_system_with(system, invocation)
            .inspect_err(|error| tracing::error!("a command handler did not run: {error}"))
            .ok();
        settle(self.world);
        result
    }
}

pub(crate) fn settle(world: &mut World) {
    let Some(mut outbox) = world.get_resource_mut::<CommandOutbox>() else {
        return;
    };
    let effects = mem::take(&mut outbox.effects);
    if !effects.is_empty()
        && let Some(mut targets) = world.remove_resource::<CommandTargets>()
    {
        let mut worlds = Worlds::new(world, &mut targets);
        for apply in effects {
            apply(&mut worlds);
        }
        world.insert_resource(targets);
        if queued_requests(world)
            && world.try_run_schedule(CommandSettle).is_ok()
            && let Err(error) = world.run_system_cached(refresh_players)
        {
            tracing::error!("the player entries of the commands did not refresh: {error}");
        }
    }
    let Some(mut outbox) = world.get_resource_mut::<CommandOutbox>() else {
        return;
    };
    let packets = mem::take(&mut outbox.packets);
    let broadcasts = mem::take(&mut outbox.broadcasts);
    if let Some(mut messages) = world.get_resource_mut::<Messages<OutboundPlayerPacket>>() {
        messages.write_batch(packets);
    }
    for broadcast in broadcasts {
        world.trigger(broadcast);
    }
}

pub(crate) fn has_health(health: Option<&Health>) -> bool {
    health.is_none_or(Health::has_health)
}

fn queued_requests(world: &World) -> bool {
    world
        .get_resource::<CommandHits>()
        .is_some_and(|hits| !hits.0.is_empty())
        || world
            .get_resource::<Messages<HealthRequest>>()
            .is_some_and(|requests| !requests.is_empty())
        || world
            .get_resource::<Messages<PlayerRequest>>()
            .is_some_and(|requests| !requests.is_empty())
        || world
            .get_resource::<Messages<BodyRequest>>()
            .is_some_and(|requests| !requests.is_empty())
}

fn refresh_players(
    mut targets: ResMut<CommandTargets>,
    players: Query<(Entity, &Owner, Option<&Health>), With<Player>>,
) {
    for (entity, &Owner(session), health) in &players {
        let Some(entry) = targets.players.get_mut(session) else {
            continue;
        };
        if entry.entity == Some(entity) {
            entry.has_health = has_health(health);
        }
    }
}

impl Executor<SourceState, Handler> for DimExecutor<'_> {
    type Error = CommandFailure;

    fn modify(
        &mut self,
        stage: usize,
        modifier: &Handler,
        source: &SourceState,
        out: &mut Vec<SourceState>,
    ) -> Result<(), CommandFailure> {
        if let Place::Elsewhere(to) = self.place(modifier, source)? {
            self.defer(to, stage, source);
            return Ok(());
        }
        let invocation = self.invocation(stage, source);
        let modifier = *modifier;
        let modified: Option<ModifyResult> = self.call(invocation, |world| {
            world.get_resource::<ModifierHandlers>()?.system(modifier)
        });
        let mut outbox = self.world.get_resource_mut::<CommandOutbox>();
        let result = match modified.unwrap_or_else(|| Err(CommandFailure::failed())) {
            Ok(Modified::None) => Ok(()),
            Ok(Modified::One(source)) => {
                out.push(source);
                Ok(())
            }
            Ok(Modified::Forked) => {
                if let Some(outbox) = outbox.as_mut() {
                    out.append(&mut outbox.forked);
                }
                Ok(())
            }
            Err(failure) => Err(failure),
        };
        if let Some(mut outbox) = outbox {
            outbox.forked.clear();
        }
        result
    }

    fn run(
        &mut self,
        stage: usize,
        command: &Handler,
        source: &SourceState,
    ) -> Result<i32, CommandFailure> {
        if let Place::Elsewhere(to) = self.place(command, source)? {
            self.defer(to, stage, source);
            return Ok(0);
        }
        let invocation = self.invocation(stage, source);
        let command = *command;
        let result: CommandResult = self
            .call(invocation, |world| {
                world.get_resource::<CommandHandlers>()?.system(command)
            })
            .ok_or_else(CommandFailure::failed)?;
        result
    }

    fn report(&mut self, failure: Failure<CommandFailure>) {
        let failure = match failure {
            Failure::Command(failure) => failure,
            Failure::ForkLimit(limit) => {
                CommandFailure::translate("command.forkLimit", vec![limit.to_string().into()])
            }
        };
        let message: Text = failure.text();
        if let Some(packet) = system_message(self.output, &message) {
            self.world.write_message(packet);
        }
    }
}
