use std::borrow::Cow;

use bevy::prelude::Resource;
use mcrs_minecraft_creative_content::BuiltCreativeContent;
use mcrs_minecraft_creative_content::CreativeContent;
use mcrs_minecraft_creative_content::CustomCreativeTab;
use mcrs_minecraft_creative_content::OperatorCondition;
use mcrs_minecraft_creative_content::SearchQuery;
use mcrs_minecraft_creative_content::SessionInputs;
use mcrs_minecraft_creative_geometry::CreativeTab;
use mcrs_minecraft_creative_geometry::CreativeTabKind;
use mcrs_minecraft_creative_geometry::VisibleTabs;
use mcrs_minecraft_creative_report::CreativeReport;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource::rl;

use crate::creative_search_index::CreativeSearchIndex;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_item_tooltip::EnchantmentTooltips;

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct CustomCreativeTabs {
    pub tabs: Vec<CustomCreativeTab>,
}

#[derive(Clone, Copy, Debug)]
pub struct CreativeInputs<'a> {
    pub report: Option<&'a CreativeReport>,
    pub custom_tabs: &'a [CustomCreativeTab],
    pub registries: &'a Registries,
    pub items: &'a ItemTable,
    pub enchantments: &'a EnchantmentTooltips,
    pub language: Option<&'a ClientLanguage>,
    pub operator: OperatorCondition,
}

#[derive(Clone, Debug)]
struct TabEntry {
    tab: CreativeTab,
    id: ResourceLocationBuf,
    title_key: Cow<'static, str>,
    icon: Option<ItemStack>,
}

#[derive(Resource, Clone, Debug)]
pub struct CreativeTabContent {
    lists: CreativeContent,
    search: CreativeSearchIndex,
    visible: VisibleTabs,
    operator: OperatorCondition,
    tabs: Vec<TabEntry>,
}

impl Default for CreativeTabContent {
    fn default() -> Self {
        let tabs = CreativeTab::all()
            .filter_map(|tab| {
                Some(TabEntry {
                    tab,
                    id: tab.id()?.to_buf(),
                    title_key: Cow::Borrowed(tab.title_key()?),
                    icon: None,
                })
            })
            .collect();
        Self {
            lists: CreativeContent::default(),
            search: CreativeSearchIndex::default(),
            visible: VisibleTabs::always(),
            operator: OperatorCondition::NotMet,
            tabs,
        }
    }
}

impl CreativeTabContent {
    #[must_use]
    pub fn build(inputs: CreativeInputs<'_>) -> Self {
        let enabled_features = [rl!("minecraft:vanilla").to_buf()];
        let names = RegistryNames::new(inputs.registries, inputs.items);
        let BuiltCreativeContent {
            content: lists,
            search_stacks: search_list,
        } = if inputs.report.is_some() || !inputs.custom_tabs.is_empty() {
            BuiltCreativeContent::build(
                inputs.report,
                inputs.custom_tabs,
                SessionInputs {
                    names: &names,
                    items: inputs.items,
                    registries: inputs.registries,
                    enabled_features: &enabled_features,
                    operator: inputs.operator,
                },
            )
        } else {
            BuiltCreativeContent::default()
        };
        let search = CreativeSearchIndex::build(
            search_list,
            inputs.items,
            inputs.registries,
            inputs.enchantments,
            inputs.language,
        );
        let mut tabs: Vec<TabEntry> =
            Vec::with_capacity(CreativeTab::COUNT + inputs.custom_tabs.len());
        for tab in CreativeTab::all() {
            let (Some(id), Some(title_key), Some(icon_id)) =
                (tab.id(), tab.title_key(), tab.icon())
            else {
                continue;
            };
            let icon = inputs
                .items
                .id(NameTable::Item, icon_id)
                .and_then(|item_id| Some(ItemStack::new(Kind(item_id), Count::new(1)?)));
            debug_assert_eq!(tabs.len(), tab.index());
            tabs.push(TabEntry {
                tab,
                id: id.to_buf(),
                title_key: Cow::Borrowed(title_key),
                icon,
            });
        }
        let mut custom_offset = 0usize;
        for custom in inputs.custom_tabs {
            if tabs.iter().any(|entry| entry.id == custom.id) {
                continue;
            }
            let Some(tab) = CreativeTab::custom(custom_offset) else {
                break;
            };
            custom_offset += 1;
            tabs.push(TabEntry {
                tab,
                id: custom.id.clone(),
                title_key: Cow::Owned(custom.title_key.clone()),
                icon: lists.tab_icon(custom.id.as_location()).cloned(),
            });
        }
        let visible = tabs
            .iter()
            .filter(|entry| {
                entry.tab.kind() == CreativeTabKind::Items
                    && !lists.tab_list(entry.id.as_location()).is_empty()
            })
            .fold(VisibleTabs::always(), |visible, entry| {
                visible.with(entry.tab)
            });
        Self {
            lists,
            search,
            visible,
            operator: inputs.operator,
            tabs,
        }
    }

    #[must_use]
    pub fn tab_list(&self, tab: CreativeTab) -> &[ItemStack] {
        let Some(entry) = self.tabs.get(tab.index()) else {
            return &[];
        };
        self.lists.tab_list(entry.id.as_location())
    }

    #[must_use]
    pub(crate) fn tab_title_key(&self, tab: CreativeTab) -> &str {
        self.tabs
            .get(tab.index())
            .map_or("", |entry| entry.title_key.as_ref())
    }

    #[must_use]
    pub(crate) fn tab_title_cow(&self, tab: CreativeTab) -> Cow<'static, str> {
        self.tabs
            .get(tab.index())
            .map_or(Cow::Borrowed(""), |entry| entry.title_key.clone())
    }

    pub(crate) fn tab_titles(&self) -> impl Iterator<Item = (CreativeTab, &str)> {
        self.tabs
            .iter()
            .map(|entry| (entry.tab, entry.title_key.as_ref()))
    }

    pub fn tabs_holding<'a>(
        &'a self,
        stack: &'a ItemStack,
    ) -> impl Iterator<Item = CreativeTab> + 'a {
        self.tabs.iter().filter_map(move |entry| {
            let shown = entry.tab.kind() == CreativeTabKind::Items
                && self.visible.contains(entry.tab)
                && self
                    .lists
                    .tab_search_list(entry.id.as_location())
                    .iter()
                    .any(|held| held.same_components(stack));
            shown.then_some(entry.tab)
        })
    }

    #[must_use]
    pub fn search_stack(&self, at: usize) -> Option<&ItemStack> {
        self.search.stack(at)
    }

    pub fn search_hits<'a>(&'a self, query: &'a SearchQuery) -> impl Iterator<Item = usize> + 'a {
        self.search.hits(query)
    }

    pub fn search_tags<'a>(
        &'a self,
        stack: usize,
        query: &'a SearchQuery,
    ) -> impl Iterator<Item = &'a ResourceLocationBuf> + 'a {
        self.search.matching_tags(stack, query)
    }

    #[must_use]
    pub fn visible_tabs(&self) -> &VisibleTabs {
        &self.visible
    }

    #[must_use]
    pub fn tab_icon(&self, tab: CreativeTab) -> Option<&ItemStack> {
        self.tabs.get(tab.index())?.icon.as_ref()
    }

    #[must_use]
    pub fn operator(&self) -> OperatorCondition {
        self.operator
    }
}
