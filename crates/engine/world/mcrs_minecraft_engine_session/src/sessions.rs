use bevy_ecs::component::{Component, Mutable};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{DeferredWorld, FromWorld, World};
use rustc_hash::FxHashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerSession(pub u32);

impl PlayerSession {
    pub const SERVER: PlayerSession = PlayerSession(u32::MAX);
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[component(on_insert = Owner::index, on_discard = Owner::unindex)]
pub struct Owner(pub PlayerSession);

impl Owner {
    fn index(world: DeferredWorld, ctx: HookContext) {
        index_session(
            world,
            ctx,
            |&Owner(session)| session,
            |index: &mut DimPlayerIndex| &mut index.0,
        );
    }

    fn unindex(world: DeferredWorld, ctx: HookContext) {
        unindex_session(
            world,
            ctx,
            |&Owner(session)| session,
            |index: &mut DimPlayerIndex| &mut index.0,
        );
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(SessionPlacement)]
#[component(on_insert = Session::index, on_discard = Session::unindex)]
pub struct Session(pub PlayerSession);

impl Session {
    fn index(world: DeferredWorld, ctx: HookContext) {
        index_session(
            world,
            ctx,
            |&Session(session)| session,
            |anchors: &mut SessionAnchors| &mut anchors.0,
        );
    }

    fn unindex(world: DeferredWorld, ctx: HookContext) {
        unindex_session(
            world,
            ctx,
            |&Session(session)| session,
            |anchors: &mut SessionAnchors| &mut anchors.0,
        );
    }
}

fn index_session<C: Component, R: Resource<Mutability = Mutable> + FromWorld>(
    mut world: DeferredWorld,
    ctx: HookContext,
    session_of: fn(&C) -> PlayerSession,
    map: fn(&mut R) -> &mut FxHashMap<PlayerSession, Entity>,
) {
    let Some(session) = world.get::<C>(ctx.entity).map(session_of) else {
        return;
    };
    let entity = ctx.entity;
    match world.get_resource_mut::<R>() {
        Some(mut resource) => {
            map(&mut resource).insert(session, entity);
        }
        None => world.commands().queue(move |world: &mut World| {
            map(&mut world.get_resource_or_init::<R>()).insert(session, entity);
        }),
    }
}

fn unindex_session<C: Component, R: Resource<Mutability = Mutable>>(
    mut world: DeferredWorld,
    ctx: HookContext,
    session_of: fn(&C) -> PlayerSession,
    map: fn(&mut R) -> &mut FxHashMap<PlayerSession, Entity>,
) {
    let Some(session) = world.get::<C>(ctx.entity).map(session_of) else {
        return;
    };
    if let Some(mut resource) = world.get_resource_mut::<R>() {
        let entries = map(&mut resource);
        if entries.get(&session) == Some(&ctx.entity) {
            entries.remove(&session);
        }
    }
}

#[derive(Resource, Default, Debug)]
pub struct SessionAnchors(FxHashMap<PlayerSession, Entity>);

impl SessionAnchors {
    pub fn get(&self, session: PlayerSession) -> Option<Entity> {
        self.0.get(&session).copied()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Unplaced,
    Preparing(Entity),
    Joining(Entity),
    InDim(Entity),
}

impl Place {
    pub fn dim(self) -> Option<Entity> {
        match self {
            Place::Unplaced => None,
            Place::Preparing(dim) | Place::Joining(dim) | Place::InDim(dim) => Some(dim),
        }
    }

    #[must_use]
    pub fn in_world(self) -> bool {
        matches!(self, Place::Joining(_) | Place::InDim(_))
    }

    pub fn attached(self) -> Option<Entity> {
        match self {
            Place::InDim(dim) => Some(dim),
            _ => None,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionPlacement {
    place: Place,
}

impl SessionPlacement {
    pub fn new(place: Place) -> Self {
        Self { place }
    }

    pub fn place(&self) -> Place {
        self.place
    }

    pub fn set(&mut self, next: Place) {
        self.place = next;
    }
}

const FIRST_SESSION: u32 = 1;
const SESSION_END: u32 = 1 << 30;

#[derive(Resource)]
pub struct PlayerSessionCounter {
    next: u32,
}

impl Default for PlayerSessionCounter {
    fn default() -> Self {
        Self {
            next: FIRST_SESSION,
        }
    }
}

impl PlayerSessionCounter {
    pub fn next(&mut self, is_live: impl Fn(PlayerSession) -> bool) -> PlayerSession {
        loop {
            let session = PlayerSession(self.next);
            self.next = match self.next.saturating_add(1) {
                next if next < SESSION_END => next,
                _ => FIRST_SESSION,
            };
            if !is_live(session) {
                return session;
            }
        }
    }
}

#[derive(Resource, Default)]
pub struct DimPlayerIndex(pub FxHashMap<PlayerSession, Entity>);
