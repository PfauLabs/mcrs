use core::array;

use bevy::prelude::Resource;
use mcrs_minecraft_creative_content::BuiltCreativeContent;
use mcrs_minecraft_creative_content::CreativeContent;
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
use crate::saved_hotbars::SAVED_HOTBAR_SLOTS;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_item_tooltip::EnchantmentTooltips;

#[derive(Clone, Copy, Debug)]
pub struct CreativeInputs<'a> {
    pub report: Option<&'a CreativeReport>,
    pub registries: &'a Registries,
    pub items: &'a ItemTable,
    pub enchantments: &'a EnchantmentTooltips,
    pub language: Option<&'a ClientLanguage>,
    pub operator: OperatorCondition,
}

#[derive(Resource, Clone, Debug)]
pub struct CreativeTabContent {
    lists: CreativeContent,
    search: CreativeSearchIndex,
    visible: VisibleTabs,
    operator: OperatorCondition,
    icons: [Option<ItemStack>; CreativeTab::COUNT],
    saved_hotbars: Option<(u64, Box<[Option<ItemStack>; SAVED_HOTBAR_SLOTS]>)>,
}

impl Default for CreativeTabContent {
    fn default() -> Self {
        Self {
            lists: CreativeContent::default(),
            search: CreativeSearchIndex::default(),
            visible: VisibleTabs::always(),
            operator: OperatorCondition::NotMet,
            icons: [const { None }; CreativeTab::COUNT],
            saved_hotbars: None,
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
        } = match inputs.report {
            Some(report) => BuiltCreativeContent::build(
                report,
                SessionInputs {
                    names: &names,
                    items: inputs.items,
                    registries: inputs.registries,
                    enabled_features: &enabled_features,
                    operator: inputs.operator,
                },
            ),
            None => BuiltCreativeContent::default(),
        };
        let search = CreativeSearchIndex::build(
            search_list,
            inputs.items,
            inputs.registries,
            inputs.enchantments,
            inputs.language,
        );
        let visible = CreativeTab::all()
            .filter(|tab| {
                tab.kind() == CreativeTabKind::Items && !lists.tab_list(tab.id()).is_empty()
            })
            .fold(VisibleTabs::always(), VisibleTabs::with);
        let icons = array::from_fn(|index| {
            let id = inputs
                .items
                .id(NameTable::Item, CreativeTab::new(index)?.icon())?;
            Some(ItemStack::new(Kind(id), Count::new(1)?))
        });
        Self {
            lists,
            search,
            visible,
            operator: inputs.operator,
            icons,
            saved_hotbars: None,
        }
    }

    #[must_use]
    pub fn tab_list(&self, tab: CreativeTab) -> &[ItemStack] {
        self.lists.tab_list(tab.id())
    }

    pub fn tabs_holding<'a>(
        &'a self,
        stack: &'a ItemStack,
    ) -> impl Iterator<Item = CreativeTab> + 'a {
        CreativeTab::all().filter(move |tab| {
            tab.kind() == CreativeTabKind::Items
                && self.visible.contains(*tab)
                && self
                    .lists
                    .tab_search_list(tab.id())
                    .iter()
                    .any(|held| held.same_components(stack))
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
    pub fn visible_tabs(&self) -> VisibleTabs {
        self.visible
    }

    #[must_use]
    pub fn tab_icon(&self, tab: CreativeTab) -> Option<&ItemStack> {
        self.icons.get(tab.index())?.as_ref()
    }

    #[must_use]
    pub fn operator(&self) -> OperatorCondition {
        self.operator
    }

    #[must_use]
    pub(crate) fn saved_hotbars(&self) -> Option<&[Option<ItemStack>; SAVED_HOTBAR_SLOTS]> {
        self.saved_hotbars.as_ref().map(|(_, stacks)| &**stacks)
    }

    #[must_use]
    pub(crate) fn saved_hotbars_revision(&self) -> Option<u64> {
        self.saved_hotbars.as_ref().map(|(revision, _)| *revision)
    }

    pub(crate) fn set_saved_hotbars(
        &mut self,
        revision: u64,
        stacks: Box<[Option<ItemStack>; SAVED_HOTBAR_SLOTS]>,
    ) {
        self.saved_hotbars = Some((revision, stacks));
    }
}
