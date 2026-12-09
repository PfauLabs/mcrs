use crate::handlers::HandlerKey;
use crate::registrar::{Builder, CommandRegistrar, Modifiers, Registration, RegistrationError};
use bevy_ecs::resource::Resource;
use mcrs_command_graph::{BuildError, GraphBuilder};
use mcrs_minecraft_command_context::{CommandSet, SetGraph};

#[derive(Resource)]
pub struct CommandTreeBuilder<S: CommandSet> {
    builder: Builder<S>,
    next: u16,
}

impl<S: CommandSet> Default for CommandTreeBuilder<S> {
    fn default() -> Self {
        Self {
            builder: GraphBuilder::new(),
            next: 0,
        }
    }
}

impl<S: CommandSet> CommandTreeBuilder<S> {
    pub fn freeze(self) -> Result<SetGraph<S>, BuildError> {
        self.builder.freeze(S::ROOT_ORDER)
    }

    pub(crate) fn register<B: Copy + PartialEq, C>(
        &mut self,
        modifiers: Modifiers,
        build: impl FnOnce(&mut CommandRegistrar<'_, S, B>) -> Result<C, BuildError>,
    ) -> Result<Option<Registration<B, C>>, RegistrationError> {
        let key = HandlerKey(self.next);
        let next = self
            .next
            .checked_add(1)
            .ok_or(RegistrationError::TooManyCommands)?;
        let before = self.builder.clone();
        let mut registrar = CommandRegistrar::new(&mut self.builder, key);
        let built = build(&mut registrar);
        match registrar.finish(modifiers, built) {
            Ok(registration) => {
                self.next = next;
                Ok(registration)
            }
            Err(error) => {
                self.builder = before;
                Err(error)
            }
        }
    }
}
