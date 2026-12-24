use bevy_ecs::prelude::{FromWorld, Mut, World};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::SystemState;
use mcrs_command_graph::{Contains, NodeId};
use mcrs_command_reader::{Argument, ArgumentType};
use mcrs_minecraft_command::Source;
use mcrs_minecraft_command_context::{
    CommandContext, CommandFailure, CommandSet, Invocation, RunningCommand, SetLookup,
};
use std::marker::PhantomData;

#[derive(Resource)]
pub struct ArgumentReader<S: CommandSet>(SystemState<CommandContext<'static, 'static, S>>);

impl<S: CommandSet> FromWorld for ArgumentReader<S> {
    fn from_world(world: &mut World) -> Self {
        Self(SystemState::new(world))
    }
}

pub struct Reading<'v, 'r, 'w, 's, S: CommandSet> {
    context: &'r CommandContext<'w, 's, S>,
    running: &'v RunningCommand,
    invocation: &'r Invocation,
}

pub(crate) fn read_with<'v, S: CommandSet, T>(
    world: &mut World,
    running: &'v RunningCommand,
    invocation: &Invocation,
    read: impl FnOnce(&World, &Reading<'v, '_, '_, '_, S>) -> Option<Result<T, CommandFailure>>,
) -> Result<T, CommandFailure> {
    world
        .try_resource_scope(|world, mut reader: Mut<ArgumentReader<S>>| {
            let world: &World = world;
            let context = reader
                .0
                .get(world)
                .inspect_err(|error| tracing::error!("the arguments cannot be read: {error}"))
                .ok()?;
            let reading = Reading {
                context: &context,
                running,
                invocation,
            };
            read(world, &reading)
        })
        .flatten()
        .unwrap_or_else(|| Err(CommandFailure::failed()))
}

pub type Slot = Option<NodeId>;

pub struct Optional<A>(PhantomData<fn() -> A>);

pub trait Element<S: CommandSet>: 'static {
    type Value<'v>;

    fn read<'v>(
        reading: &Reading<'v, '_, '_, '_, S>,
        slot: Slot,
    ) -> Result<Self::Value<'v>, CommandFailure>;
}

pub trait Reads<S: CommandSet>: ArgumentType + 'static {
    fn last<'v>(
        reading: &Reading<'v, '_, '_, '_, S>,
        slot: Slot,
    ) -> Result<Option<Self::Value<'v>>, CommandFailure>;
}

impl<S, A> Reads<S> for A
where
    S: CommandSet<Argument: Contains<A>, Error: From<A::Error>>,
    A: for<'a, 'w, 's> Argument<Source<'a, SetLookup<'w, 's, S>>> + 'static,
{
    fn last<'v>(
        reading: &Reading<'v, '_, '_, '_, S>,
        slot: Slot,
    ) -> Result<Option<A::Value<'v>>, CommandFailure> {
        let Some(node) = slot else {
            return Ok(None);
        };
        reading
            .context
            .last_in_pass::<A>(reading.running, reading.invocation, node)
    }
}

impl<S: CommandSet, A: Reads<S>> Element<S> for A {
    type Value<'v> = A::Value<'v>;

    fn read<'v>(
        reading: &Reading<'v, '_, '_, '_, S>,
        slot: Slot,
    ) -> Result<A::Value<'v>, CommandFailure> {
        A::last(reading, slot)?.ok_or_else(CommandFailure::failed)
    }
}

impl<S: CommandSet, A: Reads<S>> Element<S> for Optional<A> {
    type Value<'v> = Option<A::Value<'v>>;

    fn read<'v>(
        reading: &Reading<'v, '_, '_, '_, S>,
        slot: Slot,
    ) -> Result<Option<A::Value<'v>>, CommandFailure> {
        A::last(reading, slot)
    }
}

#[diagnostic::on_unimplemented(
    message = "a path has at most 12 values",
    label = "this argument is number 13",
    note = "a redirect to the root starts a new path"
)]
pub trait Path<S: CommandSet>: 'static {
    type Values<'v>;
    type Push<E: Element<S>>;

    fn read<'v>(
        reading: &Reading<'v, '_, '_, '_, S>,
        slots: &[Slot],
    ) -> Result<Self::Values<'v>, CommandFailure>;
}

pub trait EndsWithArgument<S: CommandSet>: Path<S> {
    type Before: Path<S>;
    type Last: Reads<S>;
    type OrAbsent: Path<S>;
}

pub struct TooLong;

macro_rules! path {
    ([$($all:ident $i:tt)*] push $push:ty) => {
        impl<S: CommandSet, $($all: Element<S>),*> Path<S> for ($($all,)*) {
            type Values<'v> = ($($all::Value<'v>,)*);
            type Push<New: Element<S>> = $push;

            fn read<'v>(
                _reading: &Reading<'v, '_, '_, '_, S>,
                _slots: &[Slot],
            ) -> Result<Self::Values<'v>, CommandFailure> {
                Ok(($($all::read(_reading, _slots.get($i).copied().flatten())?,)*))
            }
        }
    };
    ([$($init:ident)*] last) => {
        impl<S: CommandSet, $($init: Element<S>,)* Z: Reads<S>> EndsWithArgument<S> for ($($init,)* Z,) {
            type Before = ($($init,)*);
            type Last = Z;
            type OrAbsent = ($($init,)* Optional<Z>,);
        }
    };
}

path!([] push (New,));
path!([A 0] push (A, New,));
path!([A 0 B 1] push (A, B, New,));
path!([A 0 B 1 C 2] push (A, B, C, New,));
path!([A 0 B 1 C 2 D 3] push (A, B, C, D, New,));
path!([A 0 B 1 C 2 D 3 E 4] push (A, B, C, D, E, New,));
path!([A 0 B 1 C 2 D 3 E 4 F 5] push (A, B, C, D, E, F, New,));
path!([A 0 B 1 C 2 D 3 E 4 F 5 G 6] push (A, B, C, D, E, F, G, New,));
path!([A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7] push (A, B, C, D, E, F, G, H, New,));
path!([A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7 I 8] push (A, B, C, D, E, F, G, H, I, New,));
path!([A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7 I 8 J 9] push (A, B, C, D, E, F, G, H, I, J, New,));
path!([A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7 I 8 J 9 K 10] push (A, B, C, D, E, F, G, H, I, J, K, New,));
path!([A 0 B 1 C 2 D 3 E 4 F 5 G 6 H 7 I 8 J 9 K 10 L 11] push TooLong);
path!([] last);
path!([A] last);
path!([A B] last);
path!([A B C] last);
path!([A B C D] last);
path!([A B C D E] last);
path!([A B C D E F] last);
path!([A B C D E F G] last);
path!([A B C D E F G H] last);
path!([A B C D E F G H I] last);
path!([A B C D E F G H I J] last);
path!([A B C D E F G H I J K] last);
