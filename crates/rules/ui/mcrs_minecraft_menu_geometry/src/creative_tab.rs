use mcrs_minecraft_resource::ResourceLocation;

use crate::CreativeTabKind;
use crate::creative_tab_entry::CreativeTabEntry;
use crate::creative_tabs::CREATIVE_TABS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeTab {
    index: usize,
    entry: &'static CreativeTabEntry,
}

impl CreativeTab {
    pub const COUNT: usize = CREATIVE_TABS.len();

    pub const FIRST: Self = {
        let [tab, ..] = &CREATIVE_TABS;
        Self {
            index: 0,
            entry: tab,
        }
    };

    pub const SEARCH: Self = {
        let [_, _, _, _, _, _, tab, ..] = &CREATIVE_TABS;
        assert!(
            matches!(tab.kind, CreativeTabKind::Search),
            "the seventh creative tab is the search tab"
        );
        Self {
            index: 6,
            entry: tab,
        }
    };

    #[must_use]
    pub const fn new(index: usize) -> Option<Self> {
        let tabs: &'static [CreativeTabEntry] = &CREATIVE_TABS;
        match tabs.split_at_checked(index) {
            Some((_, [tab, ..])) => Some(Self { index, entry: tab }),
            _ => None,
        }
    }

    pub fn all() -> impl Iterator<Item = Self> {
        let tabs: &'static [CreativeTabEntry] = &CREATIVE_TABS;
        tabs.iter()
            .enumerate()
            .map(|(index, entry)| Self { index, entry })
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self.index
    }

    #[must_use]
    pub const fn id(self) -> ResourceLocation<'static> {
        self.entry.id
    }

    #[must_use]
    pub const fn kind(self) -> CreativeTabKind {
        self.entry.kind
    }

    #[must_use]
    pub const fn title_key(self) -> &'static str {
        self.entry.title_key
    }

    #[must_use]
    pub const fn icon(self) -> ResourceLocation<'static> {
        self.entry.icon
    }

    pub(crate) const fn entry(self) -> &'static CreativeTabEntry {
        self.entry
    }
}
