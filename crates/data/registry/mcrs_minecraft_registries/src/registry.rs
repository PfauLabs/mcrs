use std::fmt;
use std::hash::BuildHasher;
use std::marker::PhantomData;
use std::sync::Arc;

use derive_where::derive_where;
use hashbrown::hash_table::Entry;
use hashbrown::{DefaultHashBuilder, HashTable};
use mcrs_minecraft_resource::{Registered, RegistryValue, ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_resource_id::{Id, Resolve};
use serde::de::DeserializeOwned;

pub(crate) const MAX_ENTRIES: usize = u16::MAX as usize + 1;

pub trait DataRegistryValue:
    RegistryValue + Resolve<Named: DeserializeOwned + 'static> + Send + Sync + 'static
{
}

impl<T> DataRegistryValue for T where
    T: RegistryValue + Resolve<Named: DeserializeOwned + 'static> + Send + Sync + 'static
{
}

#[derive(Debug)]
pub struct Names {
    names: Box<[ResourceLocationBuf]>,
    index: HashTable<u16>,
    hasher: DefaultHashBuilder,
    origins: Box<[Option<usize>]>,
}

impl Names {
    pub(crate) fn new(
        names: Vec<ResourceLocationBuf>,
        origins: Vec<Option<usize>>,
    ) -> Result<Self, usize> {
        if names.len() > MAX_ENTRIES {
            return Err(names.len());
        }
        let hasher = DefaultHashBuilder::default();
        let mut index = HashTable::with_capacity(names.len());
        for (name, number) in names.iter().zip(0..=u16::MAX) {
            let named = |&other: &u16| names.get(usize::from(other));
            let entry = index.entry(
                hasher.hash_one(name),
                |other| named(other) == Some(name),
                |other| named(other).map_or(0, |held| hasher.hash_one(held)),
            );
            match entry {
                Entry::Occupied(mut slot) => *slot.get_mut() = number,
                Entry::Vacant(slot) => {
                    slot.insert(number);
                }
            }
        }
        Ok(Self {
            names: names.into_boxed_slice(),
            index,
            hasher,
            origins: origins.into_boxed_slice(),
        })
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&ResourceLocationBuf> {
        self.names.get(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ResourceLocationBuf> {
        self.names.iter()
    }

    pub(crate) fn number_of(&self, name: ResourceLocation<'_>) -> Option<u16> {
        let hash = self.hasher.hash_one(name);
        self.index
            .find(hash, |&number| {
                self.get(usize::from(number))
                    .is_some_and(|held| held.as_location() == name)
            })
            .copied()
    }

    pub(crate) fn id<R>(&self, name: ResourceLocation<'_>) -> Option<Id<R>> {
        Id::checked(self.number_of(name)?, self.len())
    }

    pub(crate) fn numbered(&self) -> impl Iterator<Item = (u16, &ResourceLocationBuf)> {
        (0..=u16::MAX).zip(self.names.iter())
    }

    pub(crate) fn iter_ids<R>(
        &self,
    ) -> impl Iterator<Item = (Id<R>, &ResourceLocationBuf)> + use<'_, R> {
        let len = self.len();
        self.numbered()
            .filter_map(move |(number, name)| Some((Id::checked(number, len)?, name)))
    }

    pub(crate) fn origin(&self, number: u16) -> Option<usize> {
        self.origins.get(usize::from(number)).copied().flatten()
    }
}

pub struct Entries<'a, R> {
    names: &'a Names,
    registry: PhantomData<fn() -> R>,
}

impl<'a, R> Entries<'a, R> {
    pub(crate) fn new(names: &'a Names) -> Self {
        Self {
            names,
            registry: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn by_name<'n>(&self, name: impl Into<ResourceLocation<'n>>) -> Option<Id<R>> {
        self.names.id(name.into())
    }

    pub fn name(&self, id: Id<R>) -> Option<&'a ResourceLocationBuf> {
        self.names.get(usize::from(id.number()))
    }

    pub fn names(&self) -> &'a Names {
        self.names
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id<R>, &'a ResourceLocationBuf)> + use<'a, R> {
        self.names.iter_ids()
    }
}

#[derive_where(Clone)]
pub struct Registry<V: RegistryValue> {
    names: Arc<Names>,
    values: Arc<[V]>,
}

impl<V: RegistryValue> Registry<V> {
    pub(crate) fn new(names: Arc<Names>, values: Vec<V>) -> Self {
        Self {
            names,
            values: values.into(),
        }
    }

    pub fn key(&self) -> ResourceLocation<'static> {
        <V::Registry as Registered>::REGISTRY.location()
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn values(&self) -> &Arc<[V]> {
        &self.values
    }

    pub fn get(&self, id: Id<V::Registry>) -> Option<&V> {
        self.values.get(id.index())
    }

    pub fn name(&self, id: Id<V::Registry>) -> Option<&ResourceLocationBuf> {
        self.names.get(usize::from(id.number()))
    }

    pub fn by_name<'n>(&self, name: impl Into<ResourceLocation<'n>>) -> Option<Id<V::Registry>> {
        self.names.id(name.into())
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id<V::Registry>, &ResourceLocationBuf, &V)> {
        (self.names.iter_ids())
            .zip(self.values.iter())
            .map(|((id, name), value)| (id, name, value))
    }
}

impl<V: RegistryValue> fmt::Debug for Registry<V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry")
            .field("key", &self.key())
            .field("len", &self.len())
            .finish()
    }
}
