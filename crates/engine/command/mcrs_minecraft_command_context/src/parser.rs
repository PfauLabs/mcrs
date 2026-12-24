use crate::command_set::CommandSet;
use crate::command_tree::{CommandTree, SetGraph};
use crate::parse_world::{Fault, ParseWorld, SourceReader};
use bevy_ecs::prelude::{FromWorld, Mut, World};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::SystemState;
use mcrs_command::ParseScratch;
use mcrs_minecraft_engine_channel::SourceState;

#[derive(Resource)]
pub struct Parser<S: CommandSet> {
    reader: SourceReader<S>,
    scratch: ParseScratch<Fault<S::Error>>,
}

impl<S: CommandSet> FromWorld for Parser<S> {
    fn from_world(world: &mut World) -> Self {
        Self {
            reader: SystemState::new(world),
            scratch: ParseScratch::default(),
        }
    }
}

impl<S: CommandSet> Parser<S> {
    pub fn scope<O>(
        world: &mut World,
        source: &SourceState,
        parse: impl FnOnce(
            &SetGraph<S>,
            &mut ParseWorld<'_, S>,
            &mut ParseScratch<Fault<S::Error>>,
        ) -> O,
    ) -> Option<O> {
        world
            .try_resource_scope(|world, tree: Mut<CommandTree<S>>| {
                world.try_resource_scope(|world, mut parser: Mut<Self>| {
                    let Self { reader, scratch } = &mut *parser;
                    let mut world = ParseWorld::new(world, reader, source);
                    world.with_source(|_| ())?;
                    Some(parse(tree.graph(), &mut world, scratch))
                })
            })
            .flatten()
            .flatten()
    }
}
