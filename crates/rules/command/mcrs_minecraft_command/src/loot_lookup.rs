use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::{ResourceLocation, rl};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LootKind {
    Table,
    Predicate,
    Modifier,
}

impl LootKind {
    #[must_use]
    pub const fn registry(self) -> ResourceLocation<'static> {
        match self {
            LootKind::Table => rl!("minecraft:loot_table"),
            LootKind::Predicate => rl!("minecraft:predicate"),
            LootKind::Modifier => rl!("minecraft:item_modifier"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LootDefinition<'a> {
    Named(ResourceLocation<'a>),
    Inline(&'a NbtTag),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LootCheck {
    pub kind: LootKind,
    pub key_set: ContextKeySet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LootFault {
    Unresolved(&'static str),
    NotAllowed,
}
