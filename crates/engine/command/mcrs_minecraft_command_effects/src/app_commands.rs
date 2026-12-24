use crate::call::{Call, to_call};
use crate::command_tree_builder::CommandTreeBuilder;
use crate::effect_queue::EffectPlugin;
use crate::handlers::{HandlerKey, Handlers, Installed, RunFn, install, run_owned};
use crate::registrar::{CommandRegistrar, Modifiers, Registration, RegistrationError};
use crate::worlds::Worlds;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use mcrs_command_graph::BuildError;
use mcrs_minecraft_command_context::{
    CommandFailure, CommandResult, CommandSet, Modified, ModifyResult,
};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use std::marker::PhantomData;
use std::panic::Location;

pub fn report_registration(name: &str, result: Result<&mut App, RegistrationError>) {
    if let Err(error) = result {
        tracing::error!("{name}: {error}");
    }
}

pub trait AppCommandsExt {
    #[track_caller]
    fn add_command<A, B, C, S, M>(
        &mut self,
        build: impl FnOnce(&mut CommandRegistrar<'_, A, B>) -> Result<C, BuildError>,
        handler: S,
    ) -> Result<&mut Self, RegistrationError>
    where
        A: CommandSet,
        B: Copy + PartialEq + Send + Sync + 'static,
        C: Copy + Send + Sync + 'static,
        S: IntoSystem<In<Call<B, C>>, CommandResult, M> + Clone + Send + Sync + 'static,
        M: 'static;

    #[track_caller]
    fn add_modifying_command<A, B, C, S, M, D, N>(
        &mut self,
        build: impl FnOnce(&mut CommandRegistrar<'_, A, B>) -> Result<C, BuildError>,
        handler: S,
        modify: D,
    ) -> Result<&mut Self, RegistrationError>
    where
        A: CommandSet,
        B: Copy + PartialEq + Send + Sync + 'static,
        C: Copy + Send + Sync + 'static,
        S: IntoSystem<In<Call<B, C>>, CommandResult, M> + Clone + Send + Sync + 'static,
        M: 'static,
        D: IntoSystem<In<Call<B, C>>, ModifyResult, N> + Clone + Send + Sync + 'static,
        N: 'static;

    fn add_command_effect<E: Send + Sync + 'static>(
        &mut self,
        apply: fn(&mut Worlds<'_>, E),
    ) -> &mut Self;
}

fn register<A, B, C>(
    app: &mut App,
    caller: &'static Location<'static>,
    modifiers: Modifiers,
    build: impl FnOnce(&mut CommandRegistrar<'_, A, B>) -> Result<C, BuildError>,
) -> Result<Option<Registration<B, C>>, RegistrationError>
where
    A: CommandSet,
    B: Copy + PartialEq,
{
    app.world_mut()
        .get_resource_mut::<CommandTreeBuilder<A>>()
        .ok_or(RegistrationError::NoTree)?
        .register(caller, modifiers, build)
}

impl AppCommandsExt for App {
    #[track_caller]
    fn add_command<A, B, C, S, M>(
        &mut self,
        build: impl FnOnce(&mut CommandRegistrar<'_, A, B>) -> Result<C, BuildError>,
        handler: S,
    ) -> Result<&mut Self, RegistrationError>
    where
        A: CommandSet,
        B: Copy + PartialEq + Send + Sync + 'static,
        C: Copy + Send + Sync + 'static,
        S: IntoSystem<In<Call<B, C>>, CommandResult, M> + Clone + Send + Sync + 'static,
        M: 'static,
    {
        let Some(Registration {
            handles, key, runs, ..
        }) = register(self, Location::caller(), Modifiers::Unhandled, build)?
        else {
            return Ok(self);
        };
        Ok(self.add_dimension_plugin(HandlerPlugin {
            handles,
            key,
            branches: runs,
            system: handler,
            marker: PhantomData::<fn() -> (M, i32)>,
        }))
    }

    #[track_caller]
    fn add_modifying_command<A, B, C, S, M, D, N>(
        &mut self,
        build: impl FnOnce(&mut CommandRegistrar<'_, A, B>) -> Result<C, BuildError>,
        handler: S,
        modify: D,
    ) -> Result<&mut Self, RegistrationError>
    where
        A: CommandSet,
        B: Copy + PartialEq + Send + Sync + 'static,
        C: Copy + Send + Sync + 'static,
        S: IntoSystem<In<Call<B, C>>, CommandResult, M> + Clone + Send + Sync + 'static,
        M: 'static,
        D: IntoSystem<In<Call<B, C>>, ModifyResult, N> + Clone + Send + Sync + 'static,
        N: 'static,
    {
        let Some(Registration {
            handles,
            key,
            runs,
            modifies,
        }) = register(self, Location::caller(), Modifiers::Handled, build)?
        else {
            return Ok(self);
        };
        self.add_dimension_plugin(HandlerPlugin {
            handles,
            key,
            branches: runs,
            system: handler,
            marker: PhantomData::<fn() -> (M, i32)>,
        });
        Ok(self.add_dimension_plugin(HandlerPlugin {
            handles,
            key,
            branches: modifies,
            system: modify,
            marker: PhantomData::<fn() -> (N, Modified)>,
        }))
    }

    fn add_command_effect<E: Send + Sync + 'static>(
        &mut self,
        apply: fn(&mut Worlds<'_>, E),
    ) -> &mut Self {
        self.add_dimension_plugin(EffectPlugin { apply })
    }
}

struct HandlerPlugin<B, C, S, M> {
    handles: C,
    key: HandlerKey,
    branches: Vec<Option<B>>,
    system: S,
    marker: PhantomData<fn() -> M>,
}

impl<B: Clone, C: Clone, S: Clone, M> Clone for HandlerPlugin<B, C, S, M> {
    fn clone(&self) -> Self {
        Self {
            handles: self.handles.clone(),
            key: self.key,
            branches: self.branches.clone(),
            system: self.system.clone(),
            marker: PhantomData,
        }
    }
}

impl<B, C, S, M, O> Plugin for HandlerPlugin<B, C, S, (M, O)>
where
    B: Copy + PartialEq + Send + Sync + 'static,
    C: Copy + Send + Sync + 'static,
    S: IntoSystem<In<Call<B, C>>, Result<O, CommandFailure>, M> + Clone + Send + Sync + 'static,
    M: 'static,
    O: Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        let world = app.world_mut();
        let call: RunFn<O> = run_owned;
        let branches = self
            .branches
            .iter()
            .map(|branch| {
                let system = to_call((*branch)?, self.handles).pipe(self.system.clone());
                Some(Installed {
                    system: install(world, system),
                    call,
                })
            })
            .collect();
        world
            .get_resource_or_init::<Handlers<RunFn<O>>>()
            .insert(self.key, branches);
    }

    fn is_unique(&self) -> bool {
        false
    }
}
