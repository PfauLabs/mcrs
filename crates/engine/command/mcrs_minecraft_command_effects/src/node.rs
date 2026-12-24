use crate::ask::{Ask, Call, Suggested, TextForm};
use crate::command_tree_builder::{CommandTreeBuilder, write_suggestions};
use crate::custom_argument::{IntoArgument, TypeInstaller};
use crate::handlers::{Given, NodeSystemPlugin};
use crate::input::Input;
use crate::path::{EndsWithArgument, Optional, Path, Reads, Slot};
use crate::registrar::Builder;
use bevy_app::App;
use bevy_ecs::prelude::IntoSystem;
use mcrs_command_graph::{BuildError, ForkMode, NodeId, Suggests};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandResult, CommandSet, CommandTree, Handler, HandlerWorld, Invocation,
    ModifyResult,
};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use std::marker::PhantomData;
use std::panic::Location;

type Caller = &'static Location<'static>;
type Brand<'b> = PhantomData<fn(&'b ()) -> &'b ()>;

pub struct Place;
pub struct AtArgument;

#[derive(Clone, Copy)]
pub struct Target<'b>(Option<NodeId>, Brand<'b>);

impl Target<'_> {
    pub const ROOT: Self = Self(Some(NodeId::ROOT), PhantomData);
}

pub struct Seen<'b, A>(Slot, Brand<'b>, PhantomData<fn() -> A>);

impl<A> Clone for Seen<'_, A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A> Copy for Seen<'_, A> {}

struct Registration<'a, S: CommandSet> {
    app: &'a mut App,
    tree: CommandTreeBuilder<S>,
}

pub trait AppNodesExt {
    #[track_caller]
    fn add_command<S: CommandSet>(
        &mut self,
        name: &str,
        build: impl for<'r, 'b> FnOnce(Node<'r, 'b, S, ()>),
    ) -> &mut Self;
}

impl AppNodesExt for App {
    #[track_caller]
    fn add_command<S: CommandSet>(
        &mut self,
        name: &str,
        build: impl for<'r, 'b> FnOnce(Node<'r, 'b, S, ()>),
    ) -> &mut Self {
        let caller = Location::caller();
        if self.world().contains_resource::<CommandTree<S>>() {
            tracing::error!("{caller}: `/{name}` is added after the command tree closed");
            return self;
        }
        let tree = self
            .world_mut()
            .remove_resource::<CommandTreeBuilder<S>>()
            .unwrap_or_default();
        let mut registration = Registration { app: self, tree };
        let mut root: Node<S, ()> = Node {
            registration: &mut registration,
            node: Some(NodeId::ROOT),
            slots: Vec::new(),
            types: PhantomData,
        };
        build(root.literal(name));
        let Registration { tree, .. } = registration;
        self.insert_resource(tree);
        self
    }
}

pub struct Node<'r, 'b, S: CommandSet, P, K = Place> {
    registration: &'r mut Registration<'b, S>,
    node: Option<NodeId>,
    slots: Vec<Slot>,
    types: PhantomData<(Brand<'b>, fn() -> (P, K))>,
}

impl<'r, 'b, S: CommandSet, P: Path<S>, K> Node<'r, 'b, S, P, K> {
    pub fn here(&mut self) -> Node<'_, 'b, S, P> {
        self.at(self.node)
    }

    #[track_caller]
    pub fn literal(&mut self, name: &str) -> Node<'_, 'b, S, P> {
        let node = self.child(name, Location::caller(), |builder, parent, check| {
            builder.literal(parent, name, check)
        });
        self.at(node)
    }

    #[track_caller]
    pub fn arg<A: IntoArgument<S, M>, M>(
        &mut self,
        name: &str,
        argument: A,
    ) -> Node<'_, 'b, S, P::Push<A::Element>, AtArgument>
    where
        P::Push<A::Element>: Path<S>,
    {
        let caller = Location::caller();
        let node = self.node.and_then(|parent| {
            let mut installer = TypeInstaller {
                app: self.registration.app,
                tree: &mut self.registration.tree,
                parent,
                caller,
                faults: Vec::new(),
            };
            let argument = argument.into_argument(&mut installer);
            let faults = installer.faults;
            let node = self.child(name, caller, |builder, parent, check| {
                let handle = builder.argument(parent, name, argument, check)?;
                Ok(handle.node())
            });
            for fault in faults {
                let tree = &mut self.registration.tree;
                tree.fault(fault, node.unwrap_or(parent), caller);
            }
            node
        });
        let mut child = self.at(node);
        child.slots.push(node);
        child.retyped()
    }

    #[track_caller]
    pub fn requires(self, level: CommandLevel) -> Self {
        self.edit(Location::caller(), |builder, node| {
            builder.require(node, PermissionCheck::Require(level))
        })
    }

    pub fn in_any_world(self) -> Self {
        if let Some(node) = self.node {
            self.registration.tree.run_in_any_world(node);
        }
        self
    }

    #[track_caller]
    pub fn runs<M: 'static>(
        self,
        system: impl IntoSystem<Call<'static>, CommandResult, M> + Clone + Send + Sync + 'static,
    ) -> Self {
        self.runs_with(system, |_, _| ())
    }

    #[track_caller]
    pub fn runs_with<T: Input + 'static, M: 'static>(
        mut self,
        system: impl IntoSystem<Call<'static, T>, CommandResult, M> + Clone + Send + Sync + 'static,
        input: impl for<'v> Fn(P::Values<'v>, &'v Invocation) -> T::At<'v>
        + Clone
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let caller = Location::caller();
        let handler = self.install(system, input, caller);
        self.edit(caller, |builder, node| {
            handler.map_or(Ok(()), |handler| builder.executes(node, handler))
        })
    }

    #[track_caller]
    pub fn redirect(self, target: Target<'b>) {
        self.follow(target, None, Location::caller());
    }

    #[track_caller]
    pub fn modify<T: Input + 'static, M: 'static>(
        mut self,
        target: Target<'b>,
        system: impl IntoSystem<Call<'static, T>, ModifyResult, M> + Clone + Send + Sync + 'static,
        input: impl for<'v> Fn(P::Values<'v>, &'v Invocation) -> T::At<'v>
        + Clone
        + Send
        + Sync
        + 'static,
    ) {
        let caller = Location::caller();
        if let Some(handler) = self.install(system, input, caller) {
            self.follow(target, Some((handler, ForkMode::Single)), caller);
        }
    }

    #[track_caller]
    pub fn fork<T: Input + 'static, M: 'static>(
        mut self,
        target: Target<'b>,
        system: impl IntoSystem<Call<'static, T>, ModifyResult, M> + Clone + Send + Sync + 'static,
        input: impl for<'v> Fn(P::Values<'v>, &'v Invocation) -> T::At<'v>
        + Clone
        + Send
        + Sync
        + 'static,
    ) {
        let caller = Location::caller();
        if let Some(handler) = self.install(system, input, caller) {
            self.follow(target, Some((handler, ForkMode::Fork)), caller);
        }
    }

    pub fn target(&self) -> Target<'b> {
        Target(self.node, PhantomData)
    }

    #[track_caller]
    pub fn earlier<A: Reads<S>>(
        mut self,
        Seen(seen, ..): Seen<'b, A>,
    ) -> Node<'r, 'b, S, P::Push<Optional<A>>>
    where
        P::Push<Optional<A>>: Path<S>,
    {
        if let (Some(argument), Some(node)) = (seen, self.node) {
            let caller = Location::caller();
            self.registration.tree.promise(argument, node, caller);
        }
        self.slots.push(seen);
        self.retyped()
    }

    pub fn absent<A: Reads<S>>(mut self) -> Node<'r, 'b, S, P::Push<Optional<A>>>
    where
        P::Push<Optional<A>>: Path<S>,
    {
        self.slots.push(None);
        self.retyped()
    }

    fn at(&mut self, node: Option<NodeId>) -> Node<'_, 'b, S, P> {
        Node {
            registration: self.registration,
            node,
            slots: self.slots.clone(),
            types: PhantomData,
        }
    }

    fn retyped<Q, J>(self) -> Node<'r, 'b, S, Q, J> {
        Node {
            registration: self.registration,
            node: self.node,
            slots: self.slots,
            types: PhantomData,
        }
    }

    fn child(
        &mut self,
        name: &str,
        caller: Caller,
        add: impl FnOnce(&mut Builder<S>, NodeId, PermissionCheck) -> Result<NodeId, BuildError>,
    ) -> Option<NodeId> {
        let parent = self.node?;
        let tree = &mut self.registration.tree;
        tree.add_child(parent, name, caller, |builder, check| {
            add(builder, parent, check)
        })
    }

    fn edit(
        self,
        caller: Caller,
        edit: impl FnOnce(&mut Builder<S>, NodeId) -> Result<(), BuildError>,
    ) -> Self {
        if let Some(node) = self.node {
            let tree = &mut self.registration.tree;
            tree.edit(caller, |builder| edit(builder, node));
        }
        self
    }

    fn install<T: Input + 'static, O: 'static, M: 'static>(
        &mut self,
        system: impl IntoSystem<Call<'static, T>, Result<O, CommandFailure>, M>
        + Clone
        + Send
        + Sync
        + 'static,
        input: impl for<'v> Fn(P::Values<'v>, &'v Invocation) -> T::At<'v>
        + Clone
        + Send
        + Sync
        + 'static,
        caller: Caller,
    ) -> Option<Handler> {
        let key = self.registration.tree.next_key(self.node?, caller)?;
        let given = Given::<S, P, _>::new(&self.slots, input);
        let call = given.runs::<T, O>();
        self.registration
            .app
            .add_dimension_plugin(NodeSystemPlugin {
                key,
                system,
                given,
                call,
                marker: PhantomData,
            });
        Some(Handler::new(key.0, 0, HandlerWorld::SourceDimension))
    }

    fn follow(
        self,
        Target(target, _): Target<'b>,
        modifier: Option<(Handler, ForkMode)>,
        caller: Caller,
    ) {
        if let Some(target) = target {
            self.edit(caller, |builder, node| {
                builder.redirect(node, target, modifier)
            });
        }
    }
}

impl<'r, 'b, S: CommandSet, P: EndsWithArgument<S>> Node<'r, 'b, S, P, AtArgument> {
    pub fn seen(&self) -> Seen<'b, P::Last> {
        Seen(self.node, PhantomData, PhantomData)
    }

    pub fn optional(self) -> Node<'r, 'b, S, P::OrAbsent> {
        self.retyped()
    }

    #[track_caller]
    pub fn suggests<O: Into<Suggested> + 'static, M: 'static>(
        self,
        system: impl IntoSystem<Ask<'static>, O, M> + Clone + Send + Sync + 'static,
    ) -> Self {
        self.suggests_with(system, |_, _| ())
    }

    #[track_caller]
    pub fn suggests_with<T: Input + 'static, O: Into<Suggested> + 'static, M: 'static>(
        self,
        system: impl IntoSystem<Ask<'static, T>, O, M> + Clone + Send + Sync + 'static,
        input: impl for<'v> Fn(<P::Before as Path<S>>::Values<'v>, &'v Invocation) -> T::At<'v>
        + Clone
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let caller = Location::caller();
        let Some(node) = self.node else {
            return self;
        };
        let Some(key) = self.registration.tree.next_key(node, caller) else {
            return self;
        };
        let given = Given::<S, P::Before, _>::new(&self.slots, input);
        let call = given.asks::<T, O>();
        self.registration
            .app
            .add_dimension_plugin(NodeSystemPlugin {
                key,
                system,
                given,
                call,
                marker: PhantomData,
            });
        self.edit(caller, |builder, node| {
            let handler = Handler::new(key.0, 0, HandlerWorld::SourceDimension);
            builder.suggests(node, Suggests::Source(handler))
        })
    }

    #[track_caller]
    pub fn suggests_strings(self, strings: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let caller = Location::caller();
        let Some(node) = self.node else {
            return self;
        };
        let tree = &mut self.registration.tree;
        let form = tree.argument(node).map_or(TextForm::Free, TextForm::of);
        let mut faults = Vec::new();
        let written = write_suggestions(form, strings, &mut faults);
        for fault in faults {
            tree.fault(fault, node, caller);
        }
        self.edit(caller, |builder, node| {
            builder.suggests(node, Suggests::Strings(written))
        })
    }
}

impl<S: CommandSet> Node<'_, '_, S, ()> {
    #[track_caller]
    pub fn alias(self, name: &str) -> Self {
        if let Some(node) = self.node {
            let tree = &mut self.registration.tree;
            tree.alias(name, node, Location::caller());
        }
        self
    }
}
