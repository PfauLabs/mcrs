use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::world::{DeferredWorld, EntityWorldMut};
use mcrs_minecraft_replication::Listing;
use std::any::TypeId;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(
    immutable,
    storage = "SparseSet",
    on_insert = record::<Hidden<R>>,
    on_remove = record::<Hidden<R>>
)]
#[require(HiddenBy)]
pub struct Hidden<R: Default + Send + Sync + 'static>(pub R);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(
    immutable,
    storage = "SparseSet",
    on_insert = record::<Unlisted<R>>,
    on_remove = record::<Unlisted<R>>
)]
#[require(HiddenBy)]
pub struct Unlisted<R: Default + Send + Sync + 'static>(pub R);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(
    immutable,
    storage = "SparseSet",
    on_insert = record::<HiddenEntity<R>>,
    on_remove = record::<HiddenEntity<R>>
)]
#[require(HiddenBy)]
pub struct HiddenEntity<R: Default + Send + Sync + 'static>(pub R);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(
    immutable,
    storage = "SparseSet",
    on_insert = record::<Sees<R>>,
    on_remove = record::<Sees<R>>
)]
#[require(HiddenBy)]
pub struct Sees<R: Default + Send + Sync + 'static>(pub R);

#[derive(Component, Clone, Debug, Default)]
#[component(immutable)]
pub struct HiddenBy(Vec<Entry>);

impl HiddenBy {
    #[must_use]
    pub fn hides_row(&self) -> bool {
        self.0.iter().any(|entry| entry.scope.hides_row())
    }

    #[must_use]
    pub fn hides_entity(&self) -> bool {
        self.0
            .iter()
            .any(|entry| matches!(entry.scope, Scope::EntityAndRow | Scope::Entity))
    }

    #[must_use]
    pub fn sight(&self) -> RowSight {
        RowSight {
            reasons: self.reasons(Scope::hides_row),
            sees: self.reasons(|scope| scope == Scope::Seen),
        }
    }

    fn reasons(&self, wanted: impl Fn(Scope) -> bool) -> RowReasons {
        let entries = self.0.iter().filter(|entry| wanted(entry.scope));
        let mut reasons: Vec<TypeId> = entries.map(|entry| entry.reason).collect();
        reasons.sort_unstable();
        reasons.dedup();
        RowReasons(reasons)
    }

    pub fn restore(&self, player: &mut EntityWorldMut<'_>) {
        for entry in &self.0 {
            (entry.insert)(player);
        }
        let present = player.get::<Self>().cloned().unwrap_or_default();
        for entry in present.0.iter().filter(|entry| !self.contains(entry)) {
            (entry.remove)(player);
        }
    }

    fn contains(&self, entry: &Entry) -> bool {
        self.0.iter().any(|held| held.is_same(entry))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowReasons(Vec<TypeId>);

impl RowReasons {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowSight {
    pub reasons: RowReasons,
    pub sees: RowReasons,
}

impl RowSight {
    #[must_use]
    pub fn listing(&self) -> Listing {
        if self.reasons.is_empty() {
            Listing::Listed
        } else {
            Listing::Unlisted
        }
    }

    #[must_use]
    pub fn sees_row_of(&self, player: &Self) -> bool {
        let mut reasons = player.reasons.0.iter();
        reasons.all(|reason| self.sees.0.contains(reason))
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    reason: TypeId,
    scope: Scope,
    insert: fn(&mut EntityWorldMut<'_>),
    remove: fn(&mut EntityWorldMut<'_>),
}

impl Entry {
    fn of<M: Mark>() -> Self {
        Self {
            reason: TypeId::of::<M::Reason>(),
            scope: M::SCOPE,
            insert: |player| {
                player.insert(M::default());
            },
            remove: |player| {
                player.remove::<M>();
            },
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        self.reason == other.reason && self.scope == other.scope
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    EntityAndRow,
    Row,
    Entity,
    Seen,
}

impl Scope {
    fn hides_row(self) -> bool {
        matches!(self, Self::EntityAndRow | Self::Row)
    }
}

trait Mark: Component + Default {
    type Reason: 'static;
    const SCOPE: Scope;
}

impl<R: Default + Send + Sync + 'static> Mark for Hidden<R> {
    type Reason = R;
    const SCOPE: Scope = Scope::EntityAndRow;
}

impl<R: Default + Send + Sync + 'static> Mark for Unlisted<R> {
    type Reason = R;
    const SCOPE: Scope = Scope::Row;
}

impl<R: Default + Send + Sync + 'static> Mark for HiddenEntity<R> {
    type Reason = R;
    const SCOPE: Scope = Scope::Entity;
}

impl<R: Default + Send + Sync + 'static> Mark for Sees<R> {
    type Reason = R;
    const SCOPE: Scope = Scope::Seen;
}

fn record<M: Mark>(mut world: DeferredWorld<'_>, context: HookContext) {
    world
        .commands()
        .entity(context.entity)
        .queue_silenced(|mut player: EntityWorldMut<'_>| {
            let entry = Entry::of::<M>();
            let marked = player.contains::<M>();
            let mut reasons = player.get::<HiddenBy>().cloned().unwrap_or_default();
            if reasons.contains(&entry) == marked {
                return;
            }
            if marked {
                reasons.0.push(entry);
            } else {
                reasons.0.retain(|held| !held.is_same(&entry));
            }
            player.insert(reasons);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;

    #[derive(Default)]
    struct Vanish;

    #[derive(Default)]
    struct Crowd;

    fn hides(world: &World, player: bevy_ecs::entity::Entity) -> (bool, bool) {
        let reasons = world.get::<HiddenBy>(player).unwrap();
        (reasons.hides_entity(), reasons.hides_row())
    }

    #[test]
    fn reasons_of_one_bundle_add_up_and_each_removal_takes_only_its_own() {
        let mut world = World::new();
        let player = world
            .spawn((Hidden(Vanish), Hidden(Crowd), Unlisted(Vanish)))
            .id();
        assert_eq!(hides(&world, player), (true, true));
        world.entity_mut(player).remove::<Hidden<Vanish>>();
        assert_eq!(hides(&world, player), (true, true), "the crowd still hides");
        world.entity_mut(player).remove::<Hidden<Crowd>>();
        assert_eq!(hides(&world, player), (false, true));
        world
            .entity_mut(player)
            .insert(HiddenEntity(Crowd))
            .remove::<Unlisted<Vanish>>();
        assert_eq!(hides(&world, player), (true, false));
        world.entity_mut(player).remove::<HiddenEntity<Crowd>>();
        assert_eq!(hides(&world, player), (false, false));
    }
}
