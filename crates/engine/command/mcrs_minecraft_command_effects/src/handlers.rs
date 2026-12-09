use bevy_ecs::prelude::In;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::SystemId;
use mcrs_minecraft_command_context::{CommandResult, Handler, Invocation, ModifyResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HandlerKey(pub(crate) u16);

#[derive(Resource)]
pub struct Handlers<O: Send + Sync + 'static>(
    Vec<Option<Vec<Option<SystemId<In<Invocation>, O>>>>>,
);

impl<O: Send + Sync + 'static> Default for Handlers<O> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<O: Send + Sync + 'static> Handlers<O> {
    pub(crate) fn insert(
        &mut self,
        key: HandlerKey,
        branches: Vec<Option<SystemId<In<Invocation>, O>>>,
    ) {
        let index = usize::from(key.0);
        if self.0.len() <= index {
            self.0.resize_with(index + 1, || None);
        }
        if let Some(slot) = self.0.get_mut(index) {
            *slot = Some(branches);
        }
    }

    pub fn system(&self, handler: Handler) -> Option<SystemId<In<Invocation>, O>> {
        let branches = self.0.get(usize::from(handler.command()))?.as_ref()?;
        branches
            .get(usize::from(handler.branch()))
            .copied()
            .flatten()
    }
}

pub type CommandHandlers = Handlers<CommandResult>;
pub type ModifierHandlers = Handlers<ModifyResult>;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;
    use mcrs_minecraft_command_context::HandlerWorld;

    #[test]
    fn only_a_served_branch_of_an_inserted_key_has_a_handler() {
        let mut world = World::new();
        let system = world.register_system(|_: In<Invocation>| Ok(0));
        let mut handlers = CommandHandlers::default();
        handlers.insert(HandlerKey(1), vec![Some(system), None]);
        for (key, branch, found) in [
            (1, 0, true),
            (1, 1, false),
            (1, 2, false),
            (0, 0, false),
            (9, 0, false),
        ] {
            assert_eq!(
                handlers
                    .system(Handler::new(key, branch, HandlerWorld::Any))
                    .is_some(),
                found,
                "key {key} branch {branch}"
            );
        }
    }
}
