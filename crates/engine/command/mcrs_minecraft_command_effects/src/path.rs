use mcrs_command::Chain;
use mcrs_command_graph::NodeId;
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_minecraft_command::{Source, error_message};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandSet, Handler, Invocation, Native, NodeArgument, ParseWorld, SetGraph,
    SetLookup,
};
use std::marker::PhantomData;

pub(crate) const LONGEST_PATH: usize = 12;

pub struct Reading<'v, 'r, 'w, S: CommandSet> {
    pub(crate) world: &'r mut ParseWorld<'w, S>,
    pub(crate) graph: &'r SetGraph<S>,
    pub(crate) line: &'v str,
    pub(crate) chain: &'v Chain<Handler>,
    pub(crate) invocation: &'v Invocation,
}

impl<'v, 'r, S: CommandSet> Reading<'v, 'r, '_, S> {
    pub(crate) fn last(
        &self,
        slot: Slot,
    ) -> Result<Option<(&'r NodeArgument<S>, usize)>, CommandFailure> {
        let stage = self.invocation.stage();
        let last = slot.and_then(|node| {
            let span = self.chain.last_in_pass(stage, node)?;
            Some((node, span.start))
        });
        let Some((node, start)) = last else {
            return Ok(None);
        };
        let argument = self.graph.node(node).and_then(|node| node.argument());
        let argument = argument.ok_or_else(CommandFailure::failed)?;
        Ok(Some((argument, start)))
    }
}

pub type Slot = Option<NodeId>;

pub struct Optional<A>(PhantomData<fn() -> A>);

pub trait Element<S: CommandSet>: 'static {
    type Value<'v>;

    fn read<'v>(
        reading: &mut Reading<'v, '_, '_, S>,
        slot: Slot,
    ) -> Result<Self::Value<'v>, CommandFailure>;
}

pub trait Reads<S: CommandSet>: ArgumentType + 'static {
    fn last<'v>(
        reading: &mut Reading<'v, '_, '_, S>,
        slot: Slot,
    ) -> Result<Option<Self::Value<'v>>, CommandFailure>;
}

impl<S, A> Reads<S> for A
where
    S: CommandSet,
    A: Native<S> + for<'a, 'w, 's> Argument<Source<'a, SetLookup<'w, 's, S>>>,
{
    fn last<'v>(
        reading: &mut Reading<'v, '_, '_, S>,
        slot: Slot,
    ) -> Result<Option<A::Value<'v>>, CommandFailure> {
        let Some((argument, start)) = reading.last(slot)? else {
            return Ok(None);
        };
        let argument = A::stored(argument.native()).ok_or_else(CommandFailure::failed)?;
        let line = reading.line;
        argument
            .parse_in(&mut Reader::at(line, start), reading.world)
            .map(Some)
            .map_err(|error| CommandFailure(error_message(line, &reading.world.shown(error))))
    }
}

impl<S: CommandSet, A: Reads<S>> Element<S> for A {
    type Value<'v> = A::Value<'v>;

    fn read<'v>(
        reading: &mut Reading<'v, '_, '_, S>,
        slot: Slot,
    ) -> Result<A::Value<'v>, CommandFailure> {
        A::last(reading, slot)?.ok_or_else(CommandFailure::failed)
    }
}

impl<S: CommandSet, A: Reads<S>> Element<S> for Optional<A> {
    type Value<'v> = Option<A::Value<'v>>;

    fn read<'v>(
        reading: &mut Reading<'v, '_, '_, S>,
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
        reading: &mut Reading<'v, '_, '_, S>,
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
                _reading: &mut Reading<'v, '_, '_, S>,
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
