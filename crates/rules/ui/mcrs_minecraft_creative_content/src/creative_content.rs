use crate::{OperatorCondition, SessionInputs, group_stacks};
use alloc::{vec, vec::Vec};
use mcrs_minecraft_creative_report::{CreativeReport, ItemsTab, ListKind};
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};

#[derive(Clone, Debug, Default)]
pub struct CreativeContent {
    tabs: Vec<TabList>,
}

#[derive(Clone, Debug)]
struct TabList {
    tab: ResourceLocationBuf,
    stacks: Vec<ItemStack>,
    search: Vec<ItemStack>,
}

impl CreativeContent {
    pub(crate) fn collect<L: NameLookup>(
        report: &CreativeReport,
        session: SessionInputs<'_, L>,
    ) -> (Self, Vec<ItemStack>) {
        let mut tabs: Vec<TabList> = Vec::with_capacity(report.tabs().len());
        let mut search_list: Vec<ItemStack> = Vec::new();
        for tab in report.tabs() {
            let mut stacks = build_list(report, tab, ListKind::TabList, &session);
            remove_same_stacks(&mut stacks);
            let search = build_list(report, tab, ListKind::SearchList, &session);
            search_list.extend_from_slice(&search);
            tabs.push(TabList {
                tab: tab.id().to_buf(),
                stacks,
                search,
            });
        }
        remove_same_stacks(&mut search_list);
        (Self { tabs }, search_list)
    }

    #[must_use]
    pub fn tab_list(&self, tab: ResourceLocation<'_>) -> &[ItemStack] {
        self.tabs
            .iter()
            .find(|list| list.tab == tab)
            .map(|list| list.stacks.as_slice())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn tab_search_list(&self, tab: ResourceLocation<'_>) -> &[ItemStack] {
        self.tabs
            .iter()
            .find(|list| list.tab == tab)
            .map(|list| list.search.as_slice())
            .unwrap_or_default()
    }
}

fn build_list<L: NameLookup>(
    report: &CreativeReport,
    tab: &ItemsTab,
    kind: ListKind,
    session: &SessionInputs<'_, L>,
) -> Vec<ItemStack> {
    let mut stacks: Vec<ItemStack> = Vec::new();
    if tab.needs_operator() && session.operator == OperatorCondition::NotMet {
        return stacks;
    }
    let list = tab.list(kind);
    let saved = list.stacks();
    stacks.reserve(saved.len());
    let mut next = 0;
    for span in list.spans() {
        let fixed = saved.get(next..span.stacks.start).unwrap_or_default();
        stacks.extend(
            fixed
                .iter()
                .filter_map(|stack| read_saved(stack, session.names).ok())
                .map(|template| ItemStack::normalize(template, session.items)),
        );
        group_stacks::push_group_stacks(span.group, session, &mut stacks);
        next = span.stacks.end;
    }
    let rest = saved.get(next..).unwrap_or_default();
    stacks.extend(
        rest.iter()
            .filter_map(|stack| read_saved(stack, session.names).ok())
            .map(|template| ItemStack::normalize(template, session.items)),
    );
    stacks.retain(|stack| is_enabled(report, stack, session));
    stacks
}

fn is_enabled<L: NameLookup>(
    report: &CreativeReport,
    stack: &ItemStack,
    session: &SessionInputs<'_, L>,
) -> bool {
    let Some(item) = session.names.name(NameTable::Item, stack.kind().0) else {
        return false;
    };
    report.item_features(item).all(|flag| {
        session
            .enabled_features
            .iter()
            .any(|enabled| *enabled == flag)
    })
}

pub(crate) fn remove_same_stacks(stacks: &mut Vec<ItemStack>) {
    let mut order: Vec<usize> = (0..stacks.len()).collect();
    order.sort_by_key(|&index| {
        stacks
            .get(index)
            .map(mcrs_minecraft_item_stack::ItemStack::kind)
    });
    let mut keep = vec![true; stacks.len()];
    for item in order.chunk_by(|left, right| same_kind(stacks, *left, *right)) {
        for (at, &index) in item.iter().enumerate() {
            let Some(stack) = stacks.get(index) else {
                continue;
            };
            let earlier = item.get(..at).unwrap_or_default();
            let repeated = earlier.iter().any(|&other| {
                keep.get(other).copied().unwrap_or_default()
                    && stacks
                        .get(other)
                        .is_some_and(|other| other.same_components(stack))
            });
            if repeated && let Some(flag) = keep.get_mut(index) {
                *flag = false;
            }
        }
    }
    let mut flags = keep.into_iter();
    stacks.retain(|_| flags.next().unwrap_or(true));
}

fn same_kind(stacks: &[ItemStack], left: usize, right: usize) -> bool {
    stacks
        .get(left)
        .map(mcrs_minecraft_item_stack::ItemStack::kind)
        == stacks
            .get(right)
            .map(mcrs_minecraft_item_stack::ItemStack::kind)
}

#[derive(Clone, Debug, Default)]
pub struct BuiltCreativeContent {
    pub content: CreativeContent,
    pub search_stacks: Vec<ItemStack>,
}

impl BuiltCreativeContent {
    #[must_use]
    pub fn build<L: NameLookup>(report: &CreativeReport, session: SessionInputs<'_, L>) -> Self {
        let (content, search_stacks) = CreativeContent::collect(report, session);
        Self {
            content,
            search_stacks,
        }
    }
}
