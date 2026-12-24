use crate::ask::{Ask, Call, SourceRequest, Suggested};
use crate::input::Input;
use crate::path::{LONGEST_PATH, Path, Reading, Slot};
use bevy_app::{App, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::In;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{IntoSystem, System, SystemId, SystemInput};
use bevy_ecs::world::World;
use mcrs_minecraft_command_context::{
    CommandFailure, CommandSet, Handler, Invocation, Modified, Parser, RunningCommand,
};
use std::marker::PhantomData;
use std::mem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HandlerKey(pub(crate) u16);

#[derive(Clone, Copy)]
pub struct Installed<F> {
    pub system: Entity,
    pub call: F,
}

#[derive(Resource)]
pub struct Handlers<F: Copy + Send + Sync + 'static>(Vec<Option<Vec<Option<Installed<F>>>>>);

impl<F: Copy + Send + Sync + 'static> Default for Handlers<F> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<F: Copy + Send + Sync + 'static> Handlers<F> {
    pub(crate) fn insert(&mut self, key: HandlerKey, branches: Vec<Option<Installed<F>>>) {
        let index = usize::from(key.0);
        if self.0.len() <= index {
            self.0.resize_with(index + 1, || None);
        }
        if let Some(slot) = self.0.get_mut(index) {
            *slot = Some(branches);
        }
    }

    pub fn get(&self, handler: Handler) -> Option<Installed<F>> {
        let branches = self.0.get(usize::from(handler.command()))?.as_ref()?;
        branches
            .get(usize::from(handler.branch()))
            .copied()
            .flatten()
    }
}

pub type RunFn<O> =
    fn(&mut World, Entity, &mut RunningCommand, &Invocation) -> Result<O, CommandFailure>;
pub type AskFn = fn(&mut World, Entity, SourceRequest<'_>) -> Option<Suggested>;

pub type CommandHandlers = Handlers<RunFn<i32>>;
pub type ModifierHandlers = Handlers<RunFn<Modified>>;
pub type SourceHandlers = Handlers<AskFn>;

pub(crate) fn install<I, O, M>(world: &mut World, system: impl IntoSystem<I, O, M>) -> Entity
where
    I: SystemInput + 'static,
    O: 'static,
{
    let mut system = IntoSystem::into_system(system);
    system.initialize(world);
    world.register_system(system).entity()
}

pub(crate) fn run_owned<O: 'static>(
    world: &mut World,
    system: Entity,
    running: &mut RunningCommand,
    invocation: &Invocation,
) -> Result<O, CommandFailure> {
    lend(world, running);
    let result = run_system::<In<Invocation>, _>(world, system, invocation.clone());
    lend(world, running);
    result.unwrap_or_else(|| Err(CommandFailure::failed()))
}

fn lend(world: &mut World, running: &mut RunningCommand) {
    if let Some(mut lent) = world.get_resource_mut::<RunningCommand>() {
        mem::swap(&mut *lent, running);
    }
}

fn run_system<I: SystemInput + 'static, O: 'static>(
    world: &mut World,
    system: Entity,
    input: I::Inner<'_>,
) -> Option<O> {
    world
        .run_system_with(SystemId::<I, O>::from_entity(system), input)
        .inspect_err(|error| tracing::error!("a command system did not run: {error}"))
        .ok()
}

#[derive(Component)]
pub(crate) struct Given<S: CommandSet, P: 'static, F: Send + Sync + 'static> {
    slots: [Slot; LONGEST_PATH],
    input: F,
    path: PhantomData<fn() -> (S, P)>,
}

impl<S: CommandSet, P, F: Clone + Send + Sync + 'static> Clone for Given<S, P, F> {
    fn clone(&self) -> Self {
        Self {
            slots: self.slots,
            input: self.input.clone(),
            path: PhantomData,
        }
    }
}

impl<S: CommandSet, P, F: Send + Sync + 'static> Given<S, P, F> {
    pub(crate) fn new(path: &[Slot], input: F) -> Self {
        let mut slots = [None; LONGEST_PATH];
        for (slot, &node) in slots.iter_mut().zip(path) {
            *slot = node;
        }
        Self {
            slots,
            input,
            path: PhantomData,
        }
    }
}

impl<S: CommandSet, P: Path<S>, F: Send + Sync + 'static> Given<S, P, F> {
    pub(crate) fn runs<T: Input + 'static, O: 'static>(&self) -> RunFn<O>
    where
        F: for<'v> Fn(P::Values<'v>, &'v Invocation) -> T::At<'v>,
    {
        |world, system, running, invocation| {
            let input = Self::input::<T>(world, system, running, invocation)?;
            let line = &running.line;
            let call = Call {
                input,
                invocation,
                line,
            };
            run_system::<Call<'static, T>, _>(world, system, call)
                .unwrap_or_else(|| Err(CommandFailure::failed()))
        }
    }

    pub(crate) fn asks<T: Input + 'static, O: Into<Suggested> + 'static>(&self) -> AskFn
    where
        F: for<'v> Fn(P::Values<'v>, &'v Invocation) -> T::At<'v>,
    {
        |world, system, request| {
            let (running, invocation) = (request.running, request.invocation);
            let input = Self::input::<T>(world, system, running, invocation).ok()?;
            let ask = request.ask::<T>(input);
            run_system::<Ask<'static, T>, O>(world, system, ask).map(Into::into)
        }
    }

    fn input<'v, T: Input>(
        world: &mut World,
        system: Entity,
        running: &'v RunningCommand,
        invocation: &'v Invocation,
    ) -> Result<T::At<'v>, CommandFailure>
    where
        F: for<'a> Fn(P::Values<'a>, &'a Invocation) -> T::At<'a>,
    {
        let given = world.get::<Self>(system);
        let slots = given.ok_or_else(CommandFailure::failed)?.slots;
        let values = Parser::<S>::scope(world, &invocation.source, |graph, world, _| {
            let mut reading = Reading {
                world,
                graph,
                running,
                invocation,
            };
            P::read(&mut reading, &slots)
        });
        let values = values.unwrap_or_else(|| Err(CommandFailure::failed()))?;
        let given = world.get::<Self>(system);
        let given = given.ok_or_else(CommandFailure::failed)?;
        Ok((given.input)(values, invocation))
    }
}

#[derive(Clone, Component)]
pub(crate) struct GivenNothing<F: Send + Sync + 'static>(pub(crate) F);

impl<F: Send + Sync + 'static> GivenNothing<F> {
    pub(crate) fn asks<T: Input + 'static, O: Into<Suggested> + 'static>(&self) -> AskFn
    where
        F: for<'v> Fn((), &'v Invocation) -> T::At<'v>,
    {
        |world, system, request| {
            let input = (world.get::<Self>(system)?.0)((), request.invocation);
            let ask = request.ask::<T>(input);
            run_system::<Ask<'static, T>, O>(world, system, ask).map(Into::into)
        }
    }
}

pub(crate) struct NodeSystemPlugin<Q, G, F, M> {
    pub(crate) key: HandlerKey,
    pub(crate) system: Q,
    pub(crate) given: G,
    pub(crate) call: F,
    pub(crate) marker: PhantomData<fn() -> M>,
}

impl<Q: Clone, G: Clone, F: Copy, M> Clone for NodeSystemPlugin<Q, G, F, M> {
    fn clone(&self) -> Self {
        Self {
            key: self.key,
            system: self.system.clone(),
            given: self.given.clone(),
            call: self.call,
            marker: PhantomData,
        }
    }
}

impl<Q, G, F, I, O, M> Plugin for NodeSystemPlugin<Q, G, F, (I, O, M)>
where
    Q: IntoSystem<I, O, M> + Clone + Send + Sync + 'static,
    G: Component + Clone,
    F: Copy + Send + Sync + 'static,
    I: SystemInput + 'static,
    O: 'static,
    M: 'static,
{
    fn build(&self, app: &mut App) {
        let world = app.world_mut();
        let system = install(world, self.system.clone());
        world.entity_mut(system).insert(self.given.clone());
        world.get_resource_or_init::<Handlers<F>>().insert(
            self.key,
            vec![Some(Installed {
                system,
                call: self.call,
            })],
        );
    }

    fn is_unique(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_command_context::{CommandResult, HandlerWorld};

    #[test]
    fn only_a_served_branch_of_an_inserted_key_has_a_handler() {
        let mut world = World::new();
        let system = install(&mut world, |_: In<Invocation>| -> CommandResult { Ok(0) });
        let call: RunFn<i32> = run_owned;
        let mut handlers = CommandHandlers::default();
        handlers.insert(HandlerKey(1), vec![Some(Installed { system, call }), None]);
        for (key, branch, found) in [
            (1, 0, true),
            (1, 1, false),
            (1, 2, false),
            (0, 0, false),
            (9, 0, false),
        ] {
            assert_eq!(
                handlers
                    .get(Handler::new(key, branch, HandlerWorld::Any))
                    .is_some(),
                found,
                "key {key} branch {branch}"
            );
        }
    }
}
