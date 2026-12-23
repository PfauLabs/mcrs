use mcrs_minecraft_resource::ResourceLocation;

use crate::CreativeTabKind;
use crate::creative_tab_entry::CreativeTabEntry;
use crate::creative_tabs::CREATIVE_TABS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeTab(usize);

impl CreativeTab {
    pub const COUNT: usize = CREATIVE_TABS.len();

    pub const FIRST: Self = Self(0);

    pub const SEARCH: Self = {
        let [_, _, _, _, _, _, tab, ..] = &CREATIVE_TABS;
        assert!(
            matches!(tab.kind, CreativeTabKind::Search),
            "the seventh creative tab is the search tab"
        );
        Self(6)
    };

    #[must_use]
    pub const fn new(index: usize) -> Option<Self> {
        if index < CREATIVE_TABS.len() {
            Some(Self(index))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn custom(offset: usize) -> Option<Self> {
        match CREATIVE_TABS.len().checked_add(offset) {
            Some(index) => Some(Self(index)),
            None => None,
        }
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (0..CREATIVE_TABS.len()).filter_map(Self::new)
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }

    #[must_use]
    pub const fn id(self) -> Option<ResourceLocation<'static>> {
        match self.entry() {
            Some(entry) => Some(entry.id),
            None => None,
        }
    }

    #[must_use]
    pub const fn kind(self) -> CreativeTabKind {
        match self.entry() {
            Some(entry) => entry.kind,
            None => CreativeTabKind::Items,
        }
    }

    #[must_use]
    pub const fn title_key(self) -> Option<&'static str> {
        match self.entry() {
            Some(entry) => Some(entry.title_key),
            None => None,
        }
    }

    #[must_use]
    pub const fn icon(self) -> Option<ResourceLocation<'static>> {
        match self.entry() {
            Some(entry) => Some(entry.icon),
            None => None,
        }
    }

    pub(crate) const fn entry(self) -> Option<&'static CreativeTabEntry> {
        let tabs: &'static [CreativeTabEntry] = &CREATIVE_TABS;
        match tabs.split_at_checked(self.0) {
            Some((_, [tab, ..])) => Some(tab),
            _ => None,
        }
    }
}
