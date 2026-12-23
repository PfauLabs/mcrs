use crate::{CustomCreativeTab, OperatorCondition, SessionInputs, group_stacks};
use alloc::{vec, vec::Vec};
use mcrs_minecraft_creative_report::{CreativeReport, ItemsTab, ListKind};
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};

const VANILLA: ResourceLocation<'static> = rl!("minecraft:vanilla");
const RESERVED_TABS: [ResourceLocation<'static>; 3] = [
    rl!("minecraft:hotbar"),
    rl!("minecraft:search"),
    rl!("minecraft:inventory"),
];

#[derive(Clone, Debug, Default)]
pub struct CreativeContent {
    tabs: Vec<TabList>,
}

#[derive(Clone, Debug)]
struct TabList {
    tab: ResourceLocationBuf,
    stacks: Vec<ItemStack>,
    search: Vec<ItemStack>,
    icon: Option<ItemStack>,
}

impl CreativeContent {
    fn collect<L: NameLookup>(
        report: Option<&CreativeReport>,
        custom_tabs: &[CustomCreativeTab],
        session: SessionInputs<'_, L>,
    ) -> BuiltCreativeContent {
        let capacity = report.map_or(0, |r| r.tabs().len()) + custom_tabs.len();
        let mut tabs: Vec<TabList> = Vec::with_capacity(capacity);
        let mut search_list: Vec<ItemStack> = Vec::new();
        if let Some(report) = report {
            for tab in report.tabs() {
                let mut stacks = build_list(report, tab, ListKind::TabList, &session);
                remove_same_stacks(&mut stacks);
                let search = build_list(report, tab, ListKind::SearchList, &session);
                search_list.extend_from_slice(&search);
                tabs.push(TabList {
                    tab: tab.id().to_buf(),
                    stacks,
                    search,
                    icon: None,
                });
            }
        }
        for custom in custom_tabs {
            if RESERVED_TABS.contains(&custom.id.as_location()) {
                continue;
            }
            let gated = custom.needs_operator && session.operator == OperatorCondition::NotMet;
            let mut stacks = Vec::new();
            let mut search = Vec::new();
            if !gated {
                decode_stacks(&custom.tab_list, report, &session, &mut stacks);
                remove_same_stacks(&mut stacks);
                let source = custom.search_list.as_deref().unwrap_or(&custom.tab_list);
                decode_stacks(source, report, &session, &mut search);
            }
            search_list.extend_from_slice(&search);
            if let Some(existing) = tabs.iter_mut().find(|entry| entry.tab == custom.id) {
                existing.stacks.extend(stacks);
                remove_same_stacks(&mut existing.stacks);
                existing.search.extend(search);
            } else {
                let icon = if gated {
                    None
                } else {
                    custom
                        .icon
                        .as_ref()
                        .and_then(|saved| read_saved(saved, session.names).ok())
                        .map(|template| ItemStack::normalize(template, session.items))
                        .filter(|stack| is_enabled(report, stack, &session))
                        .or_else(|| stacks.first().cloned())
                };
                tabs.push(TabList {
                    tab: custom.id.clone(),
                    stacks,
                    search,
                    icon,
                });
            }
        }
        remove_same_stacks(&mut search_list);
        BuiltCreativeContent {
            content: Self { tabs },
            search_stacks: search_list,
        }
    }

    fn tab(&self, tab: ResourceLocation<'_>) -> Option<&TabList> {
        self.tabs.iter().find(|list| list.tab == tab)
    }

    #[must_use]
    pub fn tab_list(&self, tab: ResourceLocation<'_>) -> &[ItemStack] {
        self.tab(tab)
            .map(|list| list.stacks.as_slice())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn tab_search_list(&self, tab: ResourceLocation<'_>) -> &[ItemStack] {
        self.tab(tab)
            .map(|list| list.search.as_slice())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn tab_icon(&self, tab: ResourceLocation<'_>) -> Option<&ItemStack> {
        self.tab(tab).and_then(|list| list.icon.as_ref())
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
        decode_stacks(fixed, Some(report), session, &mut stacks);
        group_stacks::push_group_stacks(span.group, session, &mut stacks);
        next = span.stacks.end;
    }
    let rest = saved.get(next..).unwrap_or_default();
    decode_stacks(rest, Some(report), session, &mut stacks);
    stacks.retain(|stack| is_enabled(Some(report), stack, session));
    stacks
}

fn decode_stacks<L: NameLookup>(
    saved: &[NbtCompound],
    report: Option<&CreativeReport>,
    session: &SessionInputs<'_, L>,
    out: &mut Vec<ItemStack>,
) {
    for entry in saved {
        let Ok(template) = read_saved(entry, session.names) else {
            continue;
        };
        let stack = ItemStack::normalize(template, session.items);
        if is_enabled(report, &stack, session) {
            out.push(stack);
        }
    }
}

fn is_enabled<L: NameLookup>(
    report: Option<&CreativeReport>,
    stack: &ItemStack,
    session: &SessionInputs<'_, L>,
) -> bool {
    let Some(item) = session.names.name(NameTable::Item, stack.kind().0) else {
        return false;
    };
    match report {
        Some(report) => report.item_features(item).all(|flag| {
            session
                .enabled_features
                .iter()
                .any(|enabled| *enabled == flag)
        }),
        None => session
            .enabled_features
            .iter()
            .any(|enabled| *enabled == VANILLA),
    }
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
    pub fn build<L: NameLookup>(
        report: Option<&CreativeReport>,
        custom_tabs: &[CustomCreativeTab],
        session: SessionInputs<'_, L>,
    ) -> Self {
        CreativeContent::collect(report, custom_tabs, session)
    }
}
