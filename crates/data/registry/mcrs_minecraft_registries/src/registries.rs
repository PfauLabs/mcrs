use std::any::Any;
use std::fmt;
use std::sync::Arc;

use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::{
    Registered, RegistryValue, ResourceKeyBuf, ResourceLocation, ResourceLocationBuf, TagKey,
    TagKeyBuf,
};
use mcrs_minecraft_resource_id::{Id, MissingRef, Namer, ResolveError, Resolver, TagId};

use crate::origin::Origin;
use crate::registry::{Entries, Names, Registry};
use crate::source::Source;
use crate::tags::{TagTable, Tags};

pub(crate) fn key_of<R: Registered>() -> ResourceLocation<'static> {
    R::REGISTRY.location()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    Static,
    World,
    Dimension,
    Reloadable,
}

impl Stage {
    pub(crate) const ALL: [Stage; 4] = [
        Stage::Static,
        Stage::World,
        Stage::Dimension,
        Stage::Reloadable,
    ];
}

pub(crate) type Erased = Arc<dyn Any + Send + Sync>;

pub(crate) trait Codec: Send + Sync {
    fn non_empty(&self) -> bool;
    fn synced(&self) -> bool;
    fn decode(
        &self,
        names: &Arc<Names>,
        sources: Vec<Source<'_>>,
        registries: &Registries,
    ) -> Result<Erased, Vec<(usize, ResolveError)>>;
    fn validate(&self, registry: &Erased, registries: &Registries) -> Vec<(usize, String)>;
    fn encode(
        &self,
        registry: &Erased,
        at: usize,
        registries: &Registries,
    ) -> Result<NbtTag, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holding {
    Static,
    SyncedData,
    UnsyncedData,
}

#[derive(Clone)]
pub(crate) enum Kind {
    Fixed,
    Names,
    Data(Arc<dyn Codec>),
}

#[derive(Clone)]
pub(crate) struct Table {
    pub(crate) key: ResourceLocationBuf,
    pub(crate) stage: Stage,
    pub(crate) kind: Kind,
    pub(crate) names: Arc<Names>,
    pub(crate) tags: Arc<TagTable>,
    pub(crate) registry: Option<Erased>,
}

#[derive(Clone)]
pub struct Registries {
    tables: Arc<Vec<Table>>,
    index: Arc<hashbrown::HashMap<ResourceLocationBuf, usize>>,
    pub(crate) world_origins: Arc<[Origin]>,
    pub(crate) reload_origins: Arc<[Origin]>,
}

impl Registries {
    pub(crate) fn new(
        tables: Vec<Table>,
        world_origins: Arc<[Origin]>,
        reload_origins: Arc<[Origin]>,
    ) -> Self {
        let index = tables
            .iter()
            .enumerate()
            .map(|(at, table)| (table.key.clone(), at))
            .collect();
        Self {
            tables: Arc::new(tables),
            index: Arc::new(index),
            world_origins,
            reload_origins,
        }
    }

    pub fn registry<V: RegistryValue + 'static>(&self) -> Option<&Registry<V>> {
        self.table(key_of::<V::Registry>())?
            .registry
            .as_ref()?
            .downcast_ref::<Registry<V>>()
    }

    pub fn entries<R: Registered>(&self) -> Option<Entries<'_, R>> {
        Some(Entries::new(&self.table(key_of::<R>())?.names))
    }

    #[must_use]
    pub fn holding_of<'k>(&self, key: impl Into<ResourceLocation<'k>>) -> Option<Holding> {
        Some(match &self.table(key.into())?.kind {
            Kind::Fixed | Kind::Names => Holding::Static,
            Kind::Data(codec) if codec.synced() => Holding::SyncedData,
            Kind::Data(_) => Holding::UnsyncedData,
        })
    }

    pub fn names_of<'k>(&self, key: impl Into<ResourceLocation<'k>>) -> Option<&Names> {
        self.table(key.into()).map(|table| &*table.names)
    }

    pub fn id_of<'k, 'n>(
        &self,
        key: impl Into<ResourceLocation<'k>>,
        name: impl Into<ResourceLocation<'n>>,
    ) -> Option<u16> {
        self.table(key.into())?.names.number_of(name.into())
    }

    pub fn tag_id_of<'k, 'n>(
        &self,
        key: impl Into<ResourceLocation<'k>>,
        name: impl Into<ResourceLocation<'n>>,
    ) -> Option<u16> {
        self.table(key.into())?.tags.number_of(name.into())
    }

    pub fn tag_members_of<'k>(
        &self,
        key: impl Into<ResourceLocation<'k>>,
        id: u16,
    ) -> Option<&[u16]> {
        self.table(key.into())?.tags.members_of(usize::from(id))
    }

    pub fn tag_name_of<'k>(
        &self,
        key: impl Into<ResourceLocation<'k>>,
        id: u16,
    ) -> Option<&ResourceLocationBuf> {
        self.table(key.into())?.tags.name(usize::from(id))
    }

    pub fn tags_of<'s>(
        &'s self,
        key: ResourceLocation<'_>,
    ) -> Option<impl Iterator<Item = (&'s ResourceLocationBuf, &'s [u16])> + use<'s>> {
        let table = self.table(key)?;
        Some(
            table
                .tags
                .resolved()
                .map(|(_, name, members)| (name, members)),
        )
    }

    pub fn tags<R: Registered>(&self) -> Option<Tags<R>> {
        let table = self.table(key_of::<R>())?;
        Some(Tags::new(Arc::clone(&table.tags)))
    }

    #[must_use]
    pub fn is_tagged<'k, R: Registered>(
        &self,
        id: impl Into<Id<R>>,
        tag: impl Into<TagKey<'k, R>>,
    ) -> bool {
        self.table(key_of::<R>()).is_some_and(|table| {
            table
                .tags
                .id::<R>(tag.into().location())
                .is_some_and(|tag| table.tags.contains(tag.index(), id.into().index()))
        })
    }

    pub fn origin<R: Registered>(&self, id: Id<R>) -> Option<&Origin> {
        let table = self.table(key_of::<R>())?;
        self.origins(table.stage)
            .get(table.names.origin(id.number())?)
    }

    pub fn ptr_eq(a: &Registries, b: &Registries) -> bool {
        Arc::ptr_eq(&a.tables, &b.tables)
    }

    pub(crate) fn tables(&self) -> impl Iterator<Item = &Table> {
        self.tables.iter()
    }

    pub(crate) fn table(&self, key: ResourceLocation<'_>) -> Option<&Table> {
        self.tables.get(*self.index.get(&key)?)
    }

    pub(crate) fn table_mut(&mut self, key: ResourceLocation<'_>) -> Option<&mut Table> {
        let at = *self.index.get(&key)?;
        Arc::make_mut(&mut self.tables).get_mut(at)
    }

    pub(crate) fn insert(&mut self, table: Table) {
        Arc::make_mut(&mut self.index).insert(table.key.clone(), self.tables.len());
        Arc::make_mut(&mut self.tables).push(table);
    }

    pub(crate) fn origins(&self, stage: Stage) -> &[Origin] {
        match stage {
            Stage::Reloadable => &self.reload_origins,
            _ => &self.world_origins,
        }
    }
}

impl Namer for Registries {
    fn name<R: Registered>(&self, id: Id<R>) -> Option<&ResourceLocationBuf> {
        self.table(key_of::<R>())?
            .names
            .get(usize::from(id.number()))
    }

    fn tag_name<R: Registered>(&self, tag: TagId<R>) -> Option<&ResourceLocationBuf> {
        self.table(key_of::<R>())?.tags.name(tag.index())
    }

    fn name_in(&self, registry: ResourceLocation<'_>, number: u16) -> Option<ResourceLocation<'_>> {
        self.names_of(registry)?
            .get(usize::from(number))
            .map(ResourceLocationBuf::as_location)
    }

    fn tag_name_in(
        &self,
        registry: ResourceLocation<'_>,
        number: u16,
    ) -> Option<ResourceLocation<'_>> {
        self.tag_name_of(registry, number)
            .map(ResourceLocationBuf::as_location)
    }
}

impl Resolver for Registries {
    fn id<R: Registered>(&self, key: &ResourceKeyBuf<R>) -> Result<Id<R>, ResolveError> {
        let table = self.table(key_of::<R>()).ok_or_else(unbound::<R>)?;
        let name = key.location();
        table.names.id(name.as_location()).ok_or_else(|| {
            let message = format!("unknown entry {name} of {}", table.key);
            miss(table, name, Lookup::Entry, message)
        })
    }

    fn tag<R: Registered>(&self, tag: &TagKeyBuf<R>) -> Result<TagId<R>, ResolveError> {
        let table = self.table(key_of::<R>()).ok_or_else(unbound::<R>)?;
        let name = tag.location();
        table.tags.id(name.as_location()).ok_or_else(|| {
            let message = format!("unknown tag #{name} of {}", table.key);
            miss(table, name, Lookup::Tag, message)
        })
    }

    fn number_in(&self, registry: ResourceLocation<'_>, name: ResourceLocation<'_>) -> Option<u16> {
        self.id_of(registry, name)
    }

    fn tag_number_in(
        &self,
        registry: ResourceLocation<'_>,
        name: ResourceLocation<'_>,
    ) -> Option<u16> {
        self.tag_id_of(registry, name)
    }
}

#[derive(Clone, Copy)]
enum Lookup {
    Entry,
    Tag,
}

fn miss(
    table: &Table,
    name: &ResourceLocationBuf,
    lookup: Lookup,
    message: String,
) -> ResolveError {
    let missing = MissingRef {
        registry: table.key.clone(),
        name: name.clone(),
        tag: matches!(lookup, Lookup::Tag),
    };
    ResolveError::missing(missing, message)
}

fn unbound<R: Registered>() -> ResolveError {
    ResolveError::new(format!("registry {} is not loaded", R::REGISTRY))
}

impl fmt::Debug for Registries {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registries")
            .field("registries", &self.tables.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_resource::{
        Registered, RegistryKey, RegistryValue, ResourceLocationBuf, rl,
    };
    use serde::{Deserialize, Serialize};

    use super::{Holding, Registries};
    use crate::{Coverage, Declaration, Entry, RegistriesBuilder, RegistryInput, resolve_as_is};

    struct Biome;
    struct Structure;

    impl Registered for Biome {
        const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/biome"));
    }

    impl Registered for Structure {
        const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("minecraft:worldgen/structure"));
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    struct BiomeValue {}

    #[derive(Debug, Clone, Serialize, Deserialize)]
    struct StructureValue {}

    impl RegistryValue for BiomeValue {
        type Registry = Biome;
    }

    impl RegistryValue for StructureValue {
        type Registry = Structure;
    }

    resolve_as_is!(BiomeValue);
    resolve_as_is!(StructureValue);

    struct Empty;

    impl<'s> RegistryInput<'s> for Empty {
        const COVERAGE: Coverage = Coverage::Full;

        fn entries(&mut self, _declaration: &Declaration) -> Vec<Entry<'s>> {
            Vec::new()
        }
    }

    fn location(text: &str) -> ResourceLocationBuf {
        ResourceLocationBuf::read(text).unwrap()
    }

    #[test]
    fn holding_follows_the_declaration() {
        let declarations = vec![
            Declaration::fixed(location("minecraft:block"), Vec::new()),
            Declaration::data::<BiomeValue>().synced().into(),
            Declaration::data::<StructureValue>().into(),
        ];
        let (registries, _): (Registries, _) = RegistriesBuilder::new(declarations)
            .and_then(|builder| builder.build(Empty))
            .unwrap();
        let rows = [
            ("minecraft:block", Some(Holding::Static)),
            ("minecraft:worldgen/biome", Some(Holding::SyncedData)),
            ("minecraft:worldgen/structure", Some(Holding::UnsyncedData)),
            ("minecraft:nope", None),
        ];
        for (key, expected) in rows {
            assert_eq!(
                registries.holding_of(location(key).as_location()),
                expected,
                "{key}"
            );
        }
    }
}
