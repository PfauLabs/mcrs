use mcrs_minecraft_resource::ResourceLocation;

use crate::StaticEntry;

#[derive(Debug)]
pub struct KeyOrder<K: 'static> {
    names: &'static [&'static str],
    keys: &'static [Option<K>],
    ids: &'static [Option<u16>],
}

impl<K: StaticEntry> KeyOrder<K> {
    #[must_use]
    pub const fn new(
        names: &'static [&'static str],
        keys: &'static [Option<K>],
        ids: &'static [Option<u16>],
    ) -> Self {
        Self { names, keys, ids }
    }

    #[must_use]
    pub const fn names(&self) -> &'static [&'static str] {
        self.names
    }

    #[must_use]
    pub fn key(&self, id: u32) -> Option<K> {
        *self.keys.get(usize::try_from(id).ok()?)?
    }

    #[must_use]
    pub fn name(&self, id: u32) -> Option<&'static str> {
        self.names.get(usize::try_from(id).ok()?).copied()
    }

    #[must_use]
    pub fn id(&self, key: K) -> Option<u32> {
        self.ids
            .get(key.id().index())
            .copied()
            .flatten()
            .map(u32::from)
    }

    #[must_use]
    pub fn id_u16(&self, key: K) -> Option<u16> {
        self.ids.get(key.id().index()).copied().flatten()
    }

    #[must_use]
    pub fn id_of(&self, name: ResourceLocation<'_>) -> Option<u32> {
        let at = self.names.iter().position(|held| name == *held)?;
        u32::try_from(at).ok()
    }
}
