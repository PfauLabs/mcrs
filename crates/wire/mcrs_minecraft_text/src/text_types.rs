use std::fmt;

use mcrs_minecraft_resource_id::{Namer, Resolve, ResolveError, Resolver};
use serde::{Deserializer, Serialize};

pub trait TextTypes: Value {
    type EntityKey: Value;
    type Dialog: Value;
}

pub trait Value: Clone + PartialEq + fmt::Debug + Send + Sync + 'static {}

impl<T> Value for T where T: Clone + PartialEq + fmt::Debug + Send + Sync + 'static {}

pub trait Serde: Serialize + serde::de::DeserializeOwned {}

impl<T> Serde for T where T: Serialize + serde::de::DeserializeOwned {}

pub trait TextSerde: TextTypes<EntityKey: Serde, Dialog: Serde> + Serde {
    fn hover_item<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::deserialize(d)
    }
}

pub trait TextMap<A: TextTypes, B: TextTypes> {
    fn item(&self, item: &A) -> Result<B, ResolveError>;

    fn entity(&self, entity: &A::EntityKey) -> Result<B::EntityKey, ResolveError>;

    fn dialog(&self, dialog: &A::Dialog) -> Result<B::Dialog, ResolveError>;
}

pub(crate) struct Resolving<'a, C>(pub(crate) &'a C);

pub(crate) struct Naming<'a, C>(pub(crate) &'a C);

impl<I, C> TextMap<I::Named, I> for Resolving<'_, C>
where
    I: TextTypes + Resolve<Named: Clone>,
    I::Named: TextTypes<
            EntityKey = <I::EntityKey as Resolve>::Named,
            Dialog = <I::Dialog as Resolve>::Named,
        >,
    I::EntityKey: Resolve<Named: Clone>,
    I::Dialog: Resolve<Named: Clone>,
    C: Resolver,
{
    fn item(&self, item: &I::Named) -> Result<I, ResolveError> {
        I::resolve(item.clone(), self.0)
    }

    fn entity(
        &self,
        entity: &<I::Named as TextTypes>::EntityKey,
    ) -> Result<I::EntityKey, ResolveError> {
        I::EntityKey::resolve(entity.clone(), self.0)
    }

    fn dialog(&self, dialog: &<I::Named as TextTypes>::Dialog) -> Result<I::Dialog, ResolveError> {
        I::Dialog::resolve(dialog.clone(), self.0)
    }
}

impl<I, C> TextMap<I, I::Named> for Naming<'_, C>
where
    I: TextTypes + Resolve,
    I::Named: TextTypes<
            EntityKey = <I::EntityKey as Resolve>::Named,
            Dialog = <I::Dialog as Resolve>::Named,
        >,
    I::EntityKey: Resolve,
    I::Dialog: Resolve,
    C: Namer + Resolver,
{
    fn item(&self, item: &I) -> Result<I::Named, ResolveError> {
        item.name(self.0)
    }

    fn entity(
        &self,
        entity: &I::EntityKey,
    ) -> Result<<I::Named as TextTypes>::EntityKey, ResolveError> {
        entity.name(self.0)
    }

    fn dialog(&self, dialog: &I::Dialog) -> Result<<I::Named as TextTypes>::Dialog, ResolveError> {
        dialog.name(self.0)
    }
}
