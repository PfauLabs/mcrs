use crate::ask::{Ask, Call, SourceRequest, Suggested};
use crate::input::Input;
use crate::path::{LONGEST_PATH, Path, Reading, Slot};
use bevy_ecs::change_detection::Mut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{IntoSystem, RegisteredSystem, SystemId, SystemInput};
use bevy_ecs::world::{EntityRef, World};
use mcrs_command::Chain;
use mcrs_minecraft_command_context::{
    CommandFailure, CommandSet, Handler, HandlerWorld, Invocation, Parser,
};
use std::marker::PhantomData;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HandlerKey(pub(crate) u16);

#[derive(Clone, Copy)]
pub struct Installed<F> {
    pub system: Entity,
    pub call: F,
}

#[derive(Component)]
struct Definition<F: Send + Sync + 'static> {
    call: F,
    install: fn(EntityRef<'_>, &mut World) -> Option<Entity>,
}

#[derive(Component)]
struct Prototype<Q: Send + Sync + 'static, G: Send + Sync + 'static> {
    system: Q,
    given: G,
}

#[derive(Default)]
pub(crate) struct DefinitionStore {
    world: World,
    by_key: Vec<Option<Entity>>,
}

impl DefinitionStore {
    fn get(&self, index: usize) -> Option<EntityRef<'_>> {
        let definition = (*self.by_key.get(index)?)?;
        self.world.get_entity(definition).ok()
    }
}

pub(crate) struct NewHandler<'a> {
    pub(crate) key: HandlerKey,
    pub(crate) definitions: &'a mut DefinitionStore,
}

impl NewHandler<'_> {
    pub(crate) fn define<Q, G, F, I, O, M>(self, system: Q, given: G, call: F) -> Handler
    where
        Q: IntoSystem<I, O, M> + Clone + Send + Sync + 'static,
        G: Component + Clone,
        F: Send + Sync + 'static,
        I: SystemInput + 'static,
        O: 'static,
        M: 'static,
    {
        let HandlerKey(key) = self.key;
        let DefinitionStore { world, by_key } = self.definitions;
        let definition = Definition {
            call,
            install: install::<Q, G, I, O, M>,
        };
        let definition = world.spawn((definition, Prototype { system, given }));
        let definition = definition.id();
        let index = usize::from(key);
        if by_key.len() <= index {
            by_key.resize(index + 1, None);
        }
        if let Some(slot) = by_key.get_mut(index) {
            *slot = Some(definition);
        }
        Handler::new(key, HandlerWorld::SourceDimension)
    }
}

fn install<Q, G, I, O, M>(definition: EntityRef<'_>, world: &mut World) -> Option<Entity>
where
    Q: IntoSystem<I, O, M> + Clone + Send + Sync + 'static,
    G: Component + Clone,
    I: SystemInput + 'static,
    O: 'static,
    M: 'static,
{
    let Prototype { system, given } = definition.get::<Prototype<Q, G>>()?;
    let system = IntoSystem::into_system(system.clone());
    let registered = RegisteredSystem::<I, O>::new(Box::new(system));
    Some(world.spawn((registered, given.clone())).id())
}

#[derive(Clone)]
pub struct HandlerDefinitions(Arc<DefinitionStore>);

impl HandlerDefinitions {
    pub(crate) fn new(store: DefinitionStore) -> Self {
        Self(Arc::new(store))
    }
}

#[derive(Resource)]
pub struct Handlers {
    definitions: HandlerDefinitions,
    installed: Vec<Option<Entity>>,
}

impl Handlers {
    pub fn new(definitions: HandlerDefinitions) -> Self {
        let installed = vec![None; definitions.0.by_key.len()];
        Self {
            definitions,
            installed,
        }
    }

    pub fn find<F: Copy + Send + Sync + 'static>(
        world: &mut World,
        handler: Handler,
    ) -> Option<Installed<F>> {
        world
            .try_resource_scope(|world, mut handlers: Mut<Self>| {
                let Self {
                    definitions: HandlerDefinitions(definitions),
                    installed,
                } = &mut *handlers;
                let index = usize::from(handler.command());
                let definition = definitions.get(index)?;
                let &Definition { call, install } = definition.get::<Definition<F>>()?;
                let slot = installed.get_mut(index)?;
                let system = match *slot {
                    Some(system) => system,
                    None => *slot.insert(install(definition, world)?),
                };
                Some(Installed { system, call })
            })
            .flatten()
    }
}

pub type RunFn<O> =
    fn(&mut World, Entity, &str, &Chain<Handler>, &Invocation) -> Result<O, CommandFailure>;
pub type AskFn = fn(&mut World, Entity, SourceRequest<'_>) -> Option<Suggested>;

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
        |world, system, line, chain, invocation| {
            let input = Self::input::<T>(world, system, line, chain, invocation)?;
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
            let (line, chain, invocation) = (request.line, request.chain, request.invocation);
            let input = Self::input::<T>(world, system, line, chain, invocation).ok()?;
            let ask = request.ask::<T>(input);
            run_system::<Ask<'static, T>, O>(world, system, ask).map(Into::into)
        }
    }

    fn input<'v, T: Input>(
        world: &mut World,
        system: Entity,
        line: &'v str,
        chain: &'v Chain<Handler>,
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
                line,
                chain,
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::In;
    use mcrs_minecraft_command_context::CommandResult;

    #[test]
    fn only_a_defined_key_has_a_handler() {
        let mut store = DefinitionStore::default();
        let system = |_: In<Invocation>| -> CommandResult { Ok(0) };
        let call: RunFn<i32> = |_, _, _, _, _| Ok(0);
        let new = NewHandler {
            key: HandlerKey(1),
            definitions: &mut store,
        };
        new.define(system, GivenNothing(()), call);
        let mut world = World::new();
        world.insert_resource(Handlers::new(HandlerDefinitions::new(store)));
        for (key, found) in [(1, true), (0, false), (9, false)] {
            let handler = Handler::new(key, HandlerWorld::Any);
            let run = Handlers::find::<RunFn<i32>>(&mut world, handler);
            assert_eq!(run.is_some(), found, "key {key}");
            let ask = Handlers::find::<AskFn>(&mut world, handler);
            assert!(ask.is_none(), "key {key} is not a source");
        }
    }
}
