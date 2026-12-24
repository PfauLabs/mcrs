use crate::ask::{Ask, Suggested, TextForm};
use crate::command_tree_builder::{CommandTreeBuilder, TreeFault, write_suggestions};
use crate::handlers::{GivenNothing, HandlerKey, NodeSystemPlugin};
use crate::input::Input;
use crate::path::{Reading, Reads, Slot};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{FromWorld, IntoSystem, Mut, World};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{ReadOnlySystemParam, StaticSystemParam, SystemParamItem, SystemState};
use mcrs_command_graph::{NodeId, Suggests};
use mcrs_command_reader::{ArgumentType, Reader};
use mcrs_command_syntax::{LibraryError, Span, SyntaxError};
use mcrs_minecraft_command::{ErrorText, WireArgument, error_message};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandSet, Fault, Handler, HandlerWorld, Invocation, Native, NodeArgument,
    ParseWorld, PluginArgument,
};
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_text::Text;
use std::convert::Infallible;
use std::marker::PhantomData;
use std::panic::Location;

#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an argument type",
    label = "not a native type and not a `CustomArgument`",
    note = "implement `CustomArgument` for `{Self}`: a native type, a value, and `read`"
)]
pub trait CustomArgument: Clone + PartialEq + Send + Sync + 'static {
    type Native: ArgumentType + 'static;
    type Value<'a>;
    type Param: ReadOnlySystemParam + 'static;

    fn native(&self) -> Self::Native;

    fn read<'a>(
        &self,
        token: Token<'a, Self::Native>,
        param: SystemParamItem<'_, '_, Self::Param>,
    ) -> Result<Self::Value<'a>, Refusal>;

    fn suggest(&self, node: TypeNode<'_>) -> SuggestionChoice;
}

pub struct TypeNode<'a> {
    app: &'a mut App,
    key: HandlerKey,
    form: TextForm,
    faults: &'a mut Vec<TreeFault>,
}

pub struct SuggestionChoice(Suggests<Handler>);

impl TypeNode<'_> {
    pub fn suggests_native(self) -> SuggestionChoice {
        SuggestionChoice(Suggests::Type)
    }

    pub fn suggests_strings(
        self,
        strings: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> SuggestionChoice {
        let strings = write_suggestions(self.form, strings, self.faults);
        SuggestionChoice(Suggests::Strings(strings))
    }

    pub fn suggests<O: Into<Suggested> + 'static, M: 'static>(
        self,
        system: impl IntoSystem<Ask<'static>, O, M> + Clone + Send + Sync + 'static,
    ) -> SuggestionChoice {
        self.suggests_with(system, |(), _| ())
    }

    pub fn suggests_with<T: Input + 'static, O: Into<Suggested> + 'static, M: 'static>(
        self,
        system: impl IntoSystem<Ask<'static, T>, O, M> + Clone + Send + Sync + 'static,
        input: impl for<'v> Fn((), &'v Invocation) -> T::At<'v> + Clone + Send + Sync + 'static,
    ) -> SuggestionChoice {
        let given = GivenNothing(input);
        let call = given.asks::<T, O>();
        let Self { app, key, .. } = self;
        app.add_dimension_plugin(NodeSystemPlugin {
            key,
            system,
            given,
            call,
            marker: PhantomData,
        });
        let handler = Handler::new(key.0, 0, HandlerWorld::SourceDimension);
        SuggestionChoice(Suggests::Source(handler))
    }
}

pub struct Token<'a, N: ArgumentType> {
    pub value: N::Value<'a>,
    pub source: &'a SourceState,
    text: &'a str,
}

impl<'a, N: ArgumentType> Token<'a, N> {
    pub fn text(&self) -> &'a str {
        self.text
    }

    pub fn parse<V>(
        &self,
        read: impl FnOnce(&mut Reader<'a>) -> Result<V, Refusal>,
    ) -> Result<V, Refusal> {
        let mut reader = Reader::at(self.text, 0);
        let value = read(&mut reader)?;
        if reader.cursor() < self.text.len() {
            let error = SyntaxError::library(LibraryError::UnknownArgument, reader.cursor());
            return Err(Refusal(error));
        }
        Ok(value)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Reason(Text);

impl ErrorText for Reason {
    fn text(&self, _: &str) -> Text {
        self.0.clone()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refusal(SyntaxError<Reason>);

impl Refusal {
    pub fn at(position: usize, text: impl Into<Text>) -> Self {
        Self(SyntaxError::argument(Reason(text.into()), position))
    }
}

impl From<Text> for Refusal {
    fn from(text: Text) -> Self {
        Self(SyntaxError::unplaced(Reason(text)))
    }
}

impl From<&str> for Refusal {
    fn from(text: &str) -> Self {
        Text::from(text.to_owned()).into()
    }
}

impl From<String> for Refusal {
    fn from(text: String) -> Self {
        Text::from(text).into()
    }
}

impl From<SyntaxError<Infallible>> for Refusal {
    fn from(error: SyntaxError<Infallible>) -> Self {
        Self(error.map(|never| match never {}))
    }
}

pub struct Custom<T>(PhantomData<fn() -> T>);

impl<T: CustomArgument> ArgumentType for Custom<T> {
    type Value<'a> = T::Value<'a>;
    type Error = Infallible;
}

impl<S: CommandSet, T: CustomArgument<Native: Native<S>>> Reads<S> for Custom<T> {
    fn last<'v>(
        reading: &mut Reading<'v, '_, '_, S>,
        slot: Slot,
    ) -> Result<Option<T::Value<'v>>, CommandFailure> {
        let Some((argument, start)) = reading.last(slot)? else {
            return Ok(None);
        };
        let argument = argument.plugin().ok_or_else(CommandFailure::failed)?;
        let line = &reading.running.line;
        let source = &reading.invocation.source;
        value_at::<S, T>(argument, line, start, source, reading.world)
            .map(|(value, _)| Some(value))
            .map_err(|error| CommandFailure(error_message(line, &reading.world.shown(error))))
    }
}

pub struct NativeKind;
pub struct CustomKind;

pub struct TypeInstaller<'a, S: CommandSet> {
    pub(crate) app: &'a mut App,
    pub(crate) tree: &'a mut CommandTreeBuilder<S>,
    pub(crate) parent: NodeId,
    pub(crate) caller: &'static Location<'static>,
    pub(crate) faults: Vec<TreeFault>,
}

#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an argument type of a command",
    label = "neither a native type nor a `CustomArgument` with a native type of this command set",
    note = "for a type of a plugin, write `impl CustomArgument for {Self}`"
)]
pub trait IntoArgument<S: CommandSet, K> {
    type Element: Reads<S>;

    fn into_argument(self, installer: &mut TypeInstaller<'_, S>) -> NodeArgument<S>;
}

impl<S: CommandSet, A: Native<S> + Reads<S>> IntoArgument<S, NativeKind> for A {
    type Element = A;

    fn into_argument(self, _: &mut TypeInstaller<'_, S>) -> NodeArgument<S> {
        NodeArgument::Native(self.into())
    }
}

impl<S: CommandSet, T: CustomArgument<Native: Native<S>>> IntoArgument<S, CustomKind> for T {
    type Element = Custom<T>;

    fn into_argument(self, installer: &mut TypeInstaller<'_, S>) -> NodeArgument<S> {
        installer.install(self)
    }
}

#[derive(Resource)]
struct HostTypes<T: CustomArgument>(Vec<(T, Suggests<Handler>)>);

impl<T: CustomArgument> Default for HostTypes<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<S: CommandSet> TypeInstaller<'_, S> {
    fn install<T: CustomArgument<Native: Native<S>>>(&mut self, value: T) -> NodeArgument<S> {
        let native: S::Argument = value.native().into();
        let param = SystemState::<StaticSystemParam<T::Param>>::new(&mut World::new());
        if param.meta().has_deferred() {
            let name = std::any::type_name::<T>();
            self.faults.push(TreeFault::WritingParam(name));
            return NodeArgument::Native(native);
        }
        let world = self.app.world_mut();
        let values = world.init_resource::<HostTypes<T>>();
        let known = &world.get_resource_or_init::<HostTypes<T>>().0;
        let found = known.iter().position(|(known, _)| *known == value);
        let index = found.unwrap_or(known.len());
        let known = known.get(index).map(|(_, suggests)| suggests.clone());
        let suggests = match known {
            Some(suggests) => suggests,
            None => match self.add(index, value, TextForm::of(&native)) {
                Some(suggests) => suggests,
                None => return NodeArgument::Native(native),
            },
        };
        NodeArgument::Plugin(PluginArgument {
            native,
            values,
            index,
            suggests,
            check: check::<S, T>,
            is_installed: is_installed::<T>,
        })
    }

    fn add<T: CustomArgument>(
        &mut self,
        index: usize,
        value: T,
        form: TextForm,
    ) -> Option<Suggests<Handler>> {
        let key = self.tree.next_key(self.parent, self.caller)?;
        let SuggestionChoice(suggests) = value.suggest(TypeNode {
            app: self.app,
            key,
            form,
            faults: &mut self.faults,
        });
        let mut known = self.app.world_mut().get_resource_or_init::<HostTypes<T>>();
        known.0.push((value.clone(), suggests.clone()));
        self.app.add_dimension_plugin(TypePlugin { index, value });
        Some(suggests)
    }
}

#[derive(Clone)]
struct TypePlugin<T> {
    index: usize,
    value: T,
}

impl<T: CustomArgument> Plugin for TypePlugin<T> {
    fn build(&self, app: &mut App) {
        let mut types = app.world_mut().get_resource_or_init::<DimensionTypes<T>>();
        if types.values.len() == self.index {
            types.values.push(self.value.clone());
        }
    }

    fn is_unique(&self) -> bool {
        false
    }
}

#[derive(Resource)]
struct DimensionTypes<T: CustomArgument> {
    values: Vec<T>,
    param: SystemState<StaticSystemParam<'static, 'static, T::Param>>,
}

impl<T: CustomArgument> FromWorld for DimensionTypes<T> {
    fn from_world(world: &mut World) -> Self {
        Self {
            values: Vec::new(),
            param: SystemState::new(world),
        }
    }
}

fn is_installed<T: CustomArgument>(world: &World, index: usize) -> bool {
    let types = world.get_resource::<DimensionTypes<T>>();
    types.is_some_and(|types| types.values.get(index).is_some())
}

fn read_token<'a, T: CustomArgument>(
    world: &mut World,
    index: usize,
    token: Token<'a, T::Native>,
) -> Option<Result<T::Value<'a>, Refusal>> {
    world
        .try_resource_scope(|world, mut types: Mut<DimensionTypes<T>>| {
            let DimensionTypes { values, param } = &mut *types;
            let value = values.get(index)?;
            let name = std::any::type_name::<T>();
            let param = param
                .get(world)
                .inspect_err(|error| {
                    tracing::error!("the argument type {name} is not read: {error}")
                })
                .ok()?;
            Some(value.read(token, param.into_inner()))
        })
        .flatten()
}

fn value_at<'a, S: CommandSet, T: CustomArgument<Native: Native<S>>>(
    argument: &PluginArgument<S>,
    line: &'a str,
    start: usize,
    source: &'a SourceState,
    world: &mut ParseWorld<'_, S>,
) -> Result<(T::Value<'a>, usize), SyntaxError<Fault<S::Error>>> {
    let broken = || SyntaxError::argument(Fault::Broken, start);
    let native = T::Native::stored(&argument.native).ok_or_else(broken)?;
    let mut reader = Reader::at(line, start);
    let value = native.parse_in(&mut reader, world)?;
    let end = reader.cursor();
    let body = body(&argument.native, line, Span::new(start, end));
    let text = body.text(line);
    let token = Token {
        value,
        source,
        text,
    };
    read_token::<T>(world.world(), argument.index, token)
        .ok_or_else(broken)?
        .map(|value| (value, end))
        .map_err(|Refusal(error)| {
            let position = error.position.map_or(start, |offset| body.start + offset);
            let refusal = world.refuse(error_message(text, &error));
            SyntaxError::argument(refusal, position)
        })
}

fn body(native: &impl WireArgument, line: &str, token: Span) -> Span {
    let quoted = token.text(line).starts_with(['"', '\'']);
    if quoted && TextForm::of(native) == TextForm::Quotable {
        Span::new(token.start + 1, token.end - 1)
    } else {
        token
    }
}

fn check<S: CommandSet, T: CustomArgument<Native: Native<S>>>(
    argument: &PluginArgument<S>,
    line: &str,
    start: usize,
    world: &mut ParseWorld<'_, S>,
) -> Result<usize, SyntaxError<Fault<S::Error>>> {
    let source = world.source();
    value_at::<S, T>(argument, line, start, source, world).map(|(_, end)| end)
}
