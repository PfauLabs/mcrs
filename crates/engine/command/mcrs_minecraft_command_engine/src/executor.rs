use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::With;
use bevy_ecs::system::{Query, ResMut};
use bevy_ecs::world::World;
use mcrs_command::{Chain, Executor, Failure};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandTargets, CurrentLoads, Handler, HandlerWorld, Invocation, LoadCaller,
    LoadWait, Modified, PlayerMessage,
};
use mcrs_minecraft_command_effects::{
    CommandHandlers, CommandOutbox, Discarded, Installed, ModifierHandlers, RunFn, Worlds,
    deliver_outbox, discard_outbox,
};
use mcrs_minecraft_engine_bus::system_message;
use mcrs_minecraft_engine_channel::{PlayerRun, SourceState};
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_tick::CommandSettle;
use mcrs_minecraft_text::Text;
use std::mem;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ResumeWhen {
    InDimension(Entity),
    Loaded(LoadWait),
}

pub(crate) struct Deferred {
    pub(crate) when: ResumeWhen,
    pub(crate) stage: usize,
    pub(crate) sources: Vec<SourceState>,
}

pub(crate) struct DimExecutor<'a> {
    pub(crate) world: &'a mut World,
    pub(crate) here: Entity,
    pub(crate) output: PlayerSession,
    pub(crate) player_run: Option<PlayerRun>,
    pub(crate) number: u64,
    pub(crate) line: &'a str,
    pub(crate) chain: &'a Chain<Handler>,
    pub(crate) deferred: &'a mut Vec<Deferred>,
}

enum Place {
    Here,
    Elsewhere(Entity),
}

enum Called<O> {
    Ended(O),
    Waits(LoadWait),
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

    fn defer(&mut self, when: ResumeWhen, stage: usize, source: &SourceState) {
        match self
            .deferred
            .iter_mut()
            .find(|deferred| deferred.when == when && deferred.stage == stage)
        {
            Some(deferred) => deferred.sources.push(source.clone()),
            None => self.deferred.push(Deferred {
                when,
                stage,
                sources: vec![source.clone()],
            }),
        }
    }

    fn invocation(&self, stage: usize, source: &SourceState) -> Invocation {
        let message = self
            .player_run
            .filter(|run| stage < run.stages)
            .map(|run| PlayerMessage {
                timestamp: run.timestamp,
            });
        Invocation::new(self.output, source.clone(), stage, message)
    }

    fn call<O: 'static>(
        &mut self,
        invocation: &Invocation,
        pick: impl FnOnce(&World) -> Option<Installed<RunFn<O>>>,
    ) -> Result<Called<O>, CommandFailure> {
        let Installed { system, call } = pick(self.world).ok_or_else(CommandFailure::failed)?;
        CurrentLoads::begin(
            self.world,
            LoadCaller::Line {
                number: self.number,
            },
        );
        let result = call(self.world, system, self.line, self.chain, invocation);
        let result = match (result, CurrentLoads::end(self.world)) {
            (Err(_), Some(wait)) => {
                if discard_outbox(self.world) == Discarded::Output {
                    tracing::warn!(
                        "a system of `/{}` wrote before it loaded its data: this output is \
                         dropped, and the system runs again",
                        self.line
                    );
                }
                Ok(Called::Waits(wait))
            }
            (result, _) => result.map(Called::Ended),
        };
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
        for effect in effects {
            (effect.apply)(&mut worlds);
        }
        world.insert_resource(targets);
        if world.try_run_schedule(CommandSettle).is_ok()
            && let Err(error) = world.run_system_cached(refresh_players)
        {
            tracing::error!("the player entries of the commands did not refresh: {error}");
        }
    }
    deliver_outbox(world);
}

pub(crate) fn has_health(health: Option<&Health>) -> bool {
    health.is_none_or(Health::has_health)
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
            self.defer(ResumeWhen::InDimension(to), stage, source);
            return Ok(());
        }
        let invocation = self.invocation(stage, source);
        let modifier = *modifier;
        let modified = self.call(&invocation, |world| {
            world.get_resource::<ModifierHandlers>()?.get(modifier)
        });
        let modified = match modified {
            Ok(Called::Waits(wait)) => {
                self.defer(ResumeWhen::Loaded(wait), stage, source);
                return Ok(());
            }
            Ok(Called::Ended(modified)) => Ok(modified),
            Err(failure) => Err(failure),
        };
        let mut outbox = self.world.get_resource_mut::<CommandOutbox>();
        let result = match modified {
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
            self.defer(ResumeWhen::InDimension(to), stage, source);
            return Ok(0);
        }
        let invocation = self.invocation(stage, source);
        let command = *command;
        let called = self.call(&invocation, |world| {
            world.get_resource::<CommandHandlers>()?.get(command)
        })?;
        match called {
            Called::Ended(result) => Ok(result),
            Called::Waits(wait) => {
                self.defer(ResumeWhen::Loaded(wait), stage, source);
                Ok(0)
            }
        }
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
