use core::mem;

use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_enchantment::file::EnchantmentFile;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_item::component::common::EquipmentSlotGroup;
use mcrs_minecraft_item::component::predicate::ItemPredicate;
use mcrs_minecraft_item_component::{AttributeId, EnchantmentId, Kind, SlotGroup};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::{LootTable, NamedItemModifier};
use mcrs_minecraft_loot_condition::{
    BakeReport, Condition, ConditionBaker, ConditionFile, ContextParams, DynamicName,
    FloatProvider, FloatProviderFile, IntProvider, IntProviderFile, LootRegistriesMissing,
    NamedEntries, Reported, equipment_slots,
};
use mcrs_minecraft_registries::{Named, Registries, Registry};
use mcrs_minecraft_resource::{Id, Registered, ResourceLocation, ResourceLocationBuf, TagKey};

use crate::issue_owner::IssueOwner;
use crate::keyed_seed;
use crate::loot_issue::{LootIssue, LootProblem};
use crate::loot_table_file::{
    EntryFile, EntryKind as EntryKindFile, ItemSetFile, LootTableFile, PoolFile, TableFile,
    TableSetFile,
};
use crate::modifier::{CountIncrease, Modifier, ModifierOp, SetLevel};
use crate::modifier_file::{
    AttributeFile, AttributeOperation, BonusFormula, KeySetFile, LimitFile, ModifierElement,
    ModifierFile, ModifierKind, ModifierObject, ModifierSetFile, SlotsFile,
};
use crate::set_attribute::SetAttribute;
use crate::table::{Entry, EntryKind, Pool, Span, Table};
use crate::table_links::{self, ChainPlace, Edge, TableLinks};
use crate::tag_name::TagName;

pub(crate) fn bake(
    definitions: &BlockDefinitions,
    registries: &Registries,
    entries: &NamedEntries,
    issues: &mut Vec<LootIssue>,
) -> Result<Vec<Table>, LootRegistriesMissing> {
    let files = LootRegistriesMissing::require::<LootTableFile>(registries)?;
    let modifier_files = LootRegistriesMissing::require::<ModifierFile<EntryFile>>(registries)?;
    let load = Load {
        definitions,
        registries,
        entries,
        files,
        modifier_files,
        first_modifier: files.len(),
    };
    let nodes = load
        .first_modifier
        .saturating_add(load.modifier_files.len());
    let mut graph = Graph {
        names: Vec::with_capacity(nodes),
        tables: Vec::with_capacity(nodes),
        links: Vec::with_capacity(nodes),
    };
    let mut inline = Inline {
        first: nodes,
        tables: Vec::new(),
        links: Vec::new(),
    };
    for (id, name, file) in files.iter() {
        let mut baker = load.baker(file.key_set, id.index(), IssueOwner::Table, &mut inline)?;
        let mut baked = baker.table(file, "");
        baked.table.name_key = keyed_seed::name_key(name.as_str());
        graph.push(baker, baked, name, issues);
    }
    for (id, name, file) in load.modifier_files.iter() {
        let owner = load.first_modifier.saturating_add(id.index());
        let kind = IssueOwner::ItemModifier;
        let mut baker = load.baker(ContextKeySet::Generic, owner, kind, &mut inline)?;
        let modifiers = baker.modifiers(Some(file), "");
        let baked = mem::take(&mut baker.parts).baked(Box::new([]), modifiers);
        graph.push(baker, baked, name, issues);
    }
    let Graph {
        names,
        mut tables,
        mut links,
    } = graph;
    tables.append(&mut inline.tables);
    links.append(&mut inline.links);
    table_links::check(&links, &mut tables, &names, issues);
    Ok(tables)
}

struct Load<'a> {
    definitions: &'a BlockDefinitions,
    registries: &'a Registries,
    entries: &'a NamedEntries,
    files: &'a Registry<LootTableFile>,
    modifier_files: &'a Registry<ModifierFile<EntryFile>>,
    first_modifier: usize,
}

impl<'a> Load<'a> {
    fn baker<'i>(
        &self,
        key_set: ContextKeySet,
        owner: usize,
        kind: IssueOwner,
        inline: &'i mut Inline,
    ) -> Result<Baker<'a, 'i>, LootRegistriesMissing> {
        Ok(Baker {
            registries: self.registries,
            files: self.files,
            modifier_files: self.modifier_files,
            first_modifier: self.first_modifier,
            conditions: ConditionBaker::new(self.definitions, self.registries, self.entries)?,
            held: BakeReport::default(),
            key_set,
            owner,
            kind,
            problems: Vec::new(),
            parts: Parts::default(),
            inline,
        })
    }
}

struct Graph {
    names: Vec<ResourceLocationBuf>,
    tables: Vec<Table>,
    links: Vec<TableLinks>,
}

impl Graph {
    fn push(
        &mut self,
        baker: Baker<'_, '_>,
        baked: Baked,
        name: &ResourceLocationBuf,
        issues: &mut Vec<LootIssue>,
    ) {
        issues.extend(baker.problems.into_iter().map(|(path, problem)| LootIssue {
            name: name.clone(),
            owner: baker.kind,
            path,
            problem,
        }));
        self.links.push(TableLinks {
            owner: baker.owner,
            kind: baker.kind,
            checked_against: baker.key_set,
            inline: false,
            reads: baked.reads,
            edges: baked.edges,
            chains: baked.chains,
        });
        self.tables.push(baked.table);
        self.names.push(name.clone());
    }
}

struct Inline {
    first: usize,
    tables: Vec<Table>,
    links: Vec<TableLinks>,
}

#[derive(Default)]
struct Parts {
    entries: Vec<Entry>,
    items: Vec<Kind>,
    nested: Vec<Option<u32>>,
    reads: ContextParams,
    edges: Vec<Edge>,
    chains: Vec<ChainPlace>,
}

impl Parts {
    fn baked(self, pools: Box<[Pool]>, modifiers: Box<[Modifier]>) -> Baked {
        Baked {
            table: Table {
                name_key: 0,
                pools,
                entries: self.entries.into_boxed_slice(),
                items: self.items.into_boxed_slice(),
                nested: self.nested.into_boxed_slice(),
                modifiers,
            },
            reads: self.reads,
            edges: self.edges,
            chains: self.chains,
        }
    }
}

struct Baked {
    table: Table,
    reads: ContextParams,
    edges: Vec<Edge>,
    chains: Vec<ChainPlace>,
}

pub(crate) struct Baker<'a, 'i> {
    pub(crate) registries: &'a Registries,
    files: &'a Registry<LootTableFile>,
    pub(crate) modifier_files: &'a Registry<ModifierFile<EntryFile>>,
    pub(crate) first_modifier: usize,
    conditions: ConditionBaker<'a>,
    held: BakeReport,
    key_set: ContextKeySet,
    owner: usize,
    kind: IssueOwner,
    pub(crate) problems: Vec<(String, LootProblem)>,
    parts: Parts,
    inline: &'i mut Inline,
}

impl Baker<'_, '_> {
    fn table(&mut self, file: &LootTableFile, prefix: &str) -> Baked {
        let outer = mem::take(&mut self.parts);
        let pools = file
            .pools
            .iter()
            .enumerate()
            .map(|(number, pool)| self.pool(pool, &format!("{prefix}pools[{number}]")))
            .collect();
        let modifiers = self.modifiers(file.modifier.as_ref(), &format!("{prefix}modifier"));
        mem::replace(&mut self.parts, outer).baked(pools, modifiers)
    }

    fn pool(&mut self, pool: &PoolFile, path: &str) -> Pool {
        Pool {
            condition: pool
                .condition
                .as_ref()
                .map(|condition| self.condition(condition, &format!("{path}.condition"))),
            rolls: self.int_provider(&pool.rolls, &format!("{path}.rolls")),
            bonus_rolls: pool
                .bonus_rolls
                .as_ref()
                .map_or(FloatProvider::constant(0.0), |bonus_rolls| {
                    self.float_provider(bonus_rolls, &format!("{path}.bonus_rolls"))
                }),
            entries: self.entries(&pool.entries, None, &format!("{path}.entries")),
            modifiers: self.modifiers(pool.modifier.as_ref(), &format!("{path}.modifier")),
        }
    }

    pub(crate) fn entries(&mut self, files: &[EntryFile], parent: Option<u32>, path: &str) -> Span {
        let start = index_of(self.parts.entries.len());
        for _ in files {
            self.parts.entries.push(Entry {
                condition: None,
                kind: EntryKind::Empty,
                modifiers: Box::new([]),
                weight: 0,
                quality: 0,
                parent,
            });
        }
        let end = index_of(self.parts.entries.len());
        for ((number, file), index) in files.iter().enumerate().zip(start..end) {
            let entry = self.entry(file, index, parent, &format!("{path}[{number}]"));
            let place = usize::try_from(index)
                .ok()
                .and_then(|index| self.parts.entries.get_mut(index));
            if let Some(place) = place {
                *place = entry;
            }
        }
        Span { start, end }
    }

    fn entry(&mut self, file: &EntryFile, index: u32, parent: Option<u32>, path: &str) -> Entry {
        let condition = file
            .condition
            .as_ref()
            .map(|condition| self.condition(condition, &format!("{path}.condition")));
        let kind = match &file.kind {
            EntryKindFile::Item { name } => {
                if let Some(item) = self.lookup::<Item>(name.as_location()) {
                    EntryKind::Item(Kind(item.number()))
                } else {
                    self.problems
                        .push((path.to_owned(), LootProblem::UnknownItem(name.to_string())));
                    EntryKind::Empty
                }
            }
            EntryKindFile::Tag { items, expand } => {
                let members = self.items(items, path);
                if *expand {
                    EntryKind::ExpandedTag(members)
                } else {
                    EntryKind::Tag(members)
                }
            }
            EntryKindFile::LootTable { value, expand } => {
                let tables = self.tables(value, path);
                if *expand {
                    EntryKind::ExpandedTables(tables)
                } else {
                    EntryKind::Tables(tables)
                }
            }
            EntryKindFile::Dynamic { name } => DynamicName::from_location(name.as_location())
                .map_or(EntryKind::Empty, EntryKind::Dynamic),
            EntryKindFile::Empty | EntryKindFile::Slots { .. } => EntryKind::Empty,
            EntryKindFile::Alternatives { children } => {
                let last = children.len().saturating_sub(1);
                for (number, child) in children.iter().enumerate().take(last) {
                    if child.condition.is_none() {
                        self.problems.push((
                            format!("{path}.children[{number}]"),
                            LootProblem::AlternativeWithoutCondition,
                        ));
                    }
                }
                EntryKind::Alternatives(self.children(children, index, path))
            }
            EntryKindFile::Sequence { children } => {
                EntryKind::Sequence(self.children(children, index, path))
            }
            EntryKindFile::Group { children } => {
                EntryKind::Group(self.children(children, index, path))
            }
        };
        Entry {
            condition,
            kind,
            modifiers: self.modifiers(file.modifier.as_ref(), &format!("{path}.modifier")),
            weight: file.weight,
            quality: file.quality,
            parent,
        }
    }

    fn children(&mut self, children: &[EntryFile], index: u32, path: &str) -> Span {
        if children.is_empty() {
            self.problems
                .push((path.to_owned(), LootProblem::NoChildren));
        }
        self.entries(children, Some(index), &format!("{path}.children"))
    }

    fn items(&mut self, set: &ItemSetFile, path: &str) -> Span {
        let start = index_of(self.parts.items.len());
        let path = format!("{path}.items");
        match set {
            ItemSetFile::Tag(TagName(name)) => {
                let tags = self.registries.tags::<Item>();
                let tag = tags.as_ref().and_then(|tags| {
                    let tag = tags.id(TagKey::new(name.as_location()))?;
                    Some(tags.members(tag).map(|item| Kind(item.number())))
                });
                match tag {
                    Some(members) => self.parts.items.extend(members),
                    None => self
                        .problems
                        .push((path, LootProblem::UnknownTag(name.to_string()))),
                }
            }
            ItemSetFile::Many(names) => {
                for name in names {
                    self.item(name, &path);
                }
            }
            ItemSetFile::One(name) => self.item(name, &path),
        }
        Span {
            start,
            end: index_of(self.parts.items.len()),
        }
    }

    fn item(&mut self, name: &ResourceLocationBuf, path: &str) {
        match self.lookup::<Item>(name.as_location()) {
            Some(item) => self.parts.items.push(Kind(item.number())),
            None => self
                .problems
                .push((path.to_owned(), LootProblem::UnknownItem(name.to_string()))),
        }
    }

    fn tables(&mut self, set: &TableSetFile, path: &str) -> Span {
        let start = index_of(self.parts.nested.len());
        let path = format!("{path}.value");
        match set {
            TableSetFile::Tag(TagName(name)) => {
                let tags = self.registries.tags::<LootTable>();
                let tag: Option<Vec<usize>> = tags.as_ref().and_then(|tags| {
                    let tag = tags.id(TagKey::new(name.as_location()))?;
                    Some(tags.members(tag).map(Id::index).collect())
                });
                match tag {
                    Some(members) => {
                        for member in members {
                            self.nest(Some(member), &path);
                        }
                    }
                    None => self
                        .problems
                        .push((path, LootProblem::UnknownTag(name.to_string()))),
                }
            }
            TableSetFile::Many(elements) => {
                for (number, element) in elements.iter().enumerate() {
                    self.table_element(element, &format!("{path}[{number}]"));
                }
            }
            TableSetFile::One(element) => self.table_element(element, &path),
        }
        Span {
            start,
            end: index_of(self.parts.nested.len()),
        }
    }

    fn table_element(&mut self, element: &TableFile, path: &str) {
        match element {
            TableFile::Key(name) => {
                let index = self.table_key(name, path);
                self.nest(index, path);
            }
            TableFile::Inline(file) => {
                let baked = self.table(file, &format!("{path}."));
                let index = self.inline.first.saturating_add(self.inline.tables.len());
                self.inline.tables.push(baked.table);
                self.inline.links.push(TableLinks {
                    owner: self.owner,
                    kind: self.kind,
                    checked_against: self.key_set,
                    inline: true,
                    reads: baked.reads,
                    edges: baked.edges,
                    chains: baked.chains,
                });
                self.nest(Some(index), path);
            }
        }
    }

    pub(crate) fn table_key(&mut self, name: &ResourceLocationBuf, path: &str) -> Option<usize> {
        let id = self.files.by_name(name.as_location());
        if id.is_none() {
            self.problems
                .push((path.to_owned(), LootProblem::UnknownTable(name.to_string())));
        }
        id.map(Id::index)
    }

    pub(crate) fn nest(&mut self, table: Option<usize>, path: &str) -> u32 {
        let slot = self.parts.nested.len();
        let table = table.and_then(|table| u32::try_from(table).ok());
        self.parts.nested.push(table);
        if table.is_some() {
            self.parts.edges.push(Edge {
                slot,
                path: path.to_owned(),
            });
        }
        index_of(slot)
    }

    pub(crate) fn condition(&mut self, file: &ConditionFile, path: &str) -> Condition {
        let condition = self.conditions.condition(file);
        let condition = self.hold(condition);
        self.take_problems(path);
        self.check(condition.reads(), path);
        condition
    }

    fn int_provider(&mut self, file: &IntProviderFile, path: &str) -> IntProvider {
        let provider = self.held_int(file);
        self.take_problems(path);
        self.check(provider.reads(), path);
        provider
    }

    fn float_provider(&mut self, file: &FloatProviderFile, path: &str) -> FloatProvider {
        let provider = self.held_float(file);
        self.take_problems(path);
        self.check(provider.reads(), path);
        provider
    }

    fn hold<T>(&mut self, baked: Reported<T>) -> T {
        self.held.problems.extend(baked.report.problems);
        self.held.longest_chain = self.held.longest_chain.max(baked.report.longest_chain);
        baked.value
    }

    fn held_int(&mut self, file: &IntProviderFile) -> IntProvider {
        let provider = self.conditions.int_provider(file);
        self.hold(provider)
    }

    fn held_float(&mut self, file: &FloatProviderFile) -> FloatProvider {
        let provider = self.conditions.float_provider(file);
        self.hold(provider)
    }

    fn take_problems(&mut self, path: &str) {
        let problems = self
            .held
            .problems
            .drain(..)
            .map(|problem| (path.to_owned(), LootProblem::Condition(problem)));
        self.problems.extend(problems);
    }

    fn check(&mut self, reads: ContextParams, path: &str) {
        self.parts.reads = self.parts.reads.union(reads);
        let length = mem::take(&mut self.held.longest_chain);
        if length > 0 {
            self.parts.chains.push(ChainPlace {
                path: path.to_owned(),
                length,
            });
        }
        if let Err(problem) = reads.check(self.key_set) {
            self.problems
                .push((path.to_owned(), LootProblem::ParamNotAllowed(problem)));
        }
    }

    pub(crate) fn lookup<R: Registered>(&self, name: ResourceLocation<'_>) -> Option<Id<R>> {
        self.registries.entries::<R>()?.by_name(name)
    }
}

impl Baker<'_, '_> {
    pub(crate) fn modifiers(
        &mut self,
        file: Option<&ModifierFile<EntryFile>>,
        path: &str,
    ) -> Box<[Modifier]> {
        match file {
            None => Box::new([]),
            Some(ModifierFile::Many(list)) => self.elements(list, path),
            Some(ModifierFile::One(one)) => Box::new([self.modifier(one, path)]),
            Some(ModifierFile::Key(name)) => Box::new([self.named(name, path)]),
            Some(ModifierFile::Tag(name)) => self.tagged(name, path),
        }
    }

    fn elements(&mut self, list: &[ModifierElement<EntryFile>], path: &str) -> Box<[Modifier]> {
        list.iter()
            .enumerate()
            .map(|(number, element)| self.element(element, &format!("{path}[{number}]")))
            .collect()
    }

    fn element(&mut self, element: &ModifierElement<EntryFile>, path: &str) -> Modifier {
        match element {
            ModifierElement::Key(name) => self.named(name, path),
            ModifierElement::Inline(one) => self.modifier(one, path),
        }
    }

    fn named(&mut self, name: &ResourceLocationBuf, path: &str) -> Modifier {
        let id = self.modifier_files.by_name(name.as_location());
        let Some(id) = id else {
            self.problems.push((
                path.to_owned(),
                LootProblem::UnknownModifier(name.to_string()),
            ));
            return unresolved();
        };
        let slot = self.nest(Some(self.first_modifier.saturating_add(id.index())), path);
        Modifier {
            condition: None,
            op: ModifierOp::Named(slot),
        }
    }

    fn tagged(&mut self, TagName(name): &TagName, path: &str) -> Box<[Modifier]> {
        let tags = self.registries.tags::<NamedItemModifier>();
        let members: Option<Vec<usize>> = tags.as_ref().and_then(|tags| {
            let tag = tags.id(TagKey::new(name.as_location()))?;
            Some(tags.members(tag).map(Id::index).collect())
        });
        let Some(members) = members else {
            self.problems
                .push((path.to_owned(), LootProblem::UnknownTag(name.to_string())));
            return Box::new([]);
        };
        members
            .into_iter()
            .map(|member| {
                let slot = self.nest(Some(self.first_modifier.saturating_add(member)), path);
                Modifier {
                    condition: None,
                    op: ModifierOp::Named(slot),
                }
            })
            .collect()
    }

    fn modifier(&mut self, file: &ModifierObject<EntryFile>, path: &str) -> Modifier {
        let condition = file
            .condition
            .as_ref()
            .map(|condition| self.condition(condition, &format!("{path}.condition")));
        let op = match &file.kind {
            ModifierKind::SetCount { count, add } => ModifierOp::SetCount {
                count: self.held_int(count),
                add: *add,
            },
            ModifierKind::ExplosionDecay => ModifierOp::ExplosionDecay,
            ModifierKind::LimitCount {
                limit: LimitFile::Exact(value),
            } => {
                let value = IntProvider::constant(*value);
                ModifierOp::Limit {
                    min: Some(value.clone()),
                    max: Some(value),
                }
            }
            ModifierKind::LimitCount {
                limit: LimitFile::Range { min, max },
            } => ModifierOp::Limit {
                min: min.as_ref().map(|min| self.held_int(min)),
                max: max.as_ref().map(|max| self.held_int(max)),
            },
            ModifierKind::ApplyBonus {
                enchantment,
                formula,
            } => {
                let enchantment = self.enchantment(enchantment.as_location(), path);
                bonus(*formula, enchantment)
            }
            ModifierKind::EnchantedCountIncrease {
                enchantment,
                count,
                limit,
            } => self.enchanted_count_increase(enchantment, count, *limit, path),
            ModifierKind::SetAttributes { modifiers, replace } => {
                self.set_attributes(modifiers, *replace, path)
            }
            ModifierKind::Filtered {
                item_filter,
                on_pass,
                on_fail,
            } => self.filtered(item_filter, on_pass.as_deref(), on_fail.as_deref(), path),
            ModifierKind::Discard => ModifierOp::Discard,
            ModifierKind::SetItem { item } => self.set_item(item, path),
            ModifierKind::SetDamage { damage, add } => ModifierOp::SetDamage {
                damage: self.held_float(damage),
                add: *add,
            },
            ModifierKind::EnchantRandomly {
                options,
                only_compatible,
                ..
            } => ModifierOp::EnchantRandomly {
                options: options
                    .as_ref()
                    .map(|options| self.enchantment_set(options, path)),
                only_compatible: *only_compatible,
            },
            ModifierKind::SetEnchantments { enchantments, add } => {
                let levels = enchantments
                    .0
                    .iter()
                    .filter_map(|entry| {
                        let level = self.held_int(&entry.number);
                        let enchantment = self.enchantment(entry.key.as_location(), path)?;
                        Some(SetLevel {
                            enchantment: enchantment_id(enchantment)?,
                            level,
                        })
                    })
                    .collect();
                ModifierOp::SetEnchantments { levels, add: *add }
            }
            ModifierKind::Sequence { functions } => {
                let path = format!("{path}.functions");
                ModifierOp::Sequence(match functions {
                    ModifierSetFile::Many(list) => self.elements(list, &path),
                    ModifierSetFile::One(element) => Box::new([self.element(element, &path)]),
                    ModifierSetFile::Tag(name) => self.tagged(name, &path),
                })
            }
            kind => self.pending(kind, path),
        };
        self.take_problems(path);
        self.check(op.reads(), path);
        Modifier { condition, op }
    }

    fn pending(&mut self, kind: &ModifierKind<EntryFile>, path: &str) -> ModifierOp {
        match kind {
            ModifierKind::SetContents { entries, .. } => {
                self.entries(entries, None, &format!("{path}.entries"));
            }
            ModifierKind::ModifyContents { modifier, .. } => {
                self.modifiers(Some(modifier), &format!("{path}.modifier"));
            }
            ModifierKind::SetLootTable { loot_table_id, .. } => {
                self.table_key(loot_table_id, &format!("{path}.loot_table_id"));
            }
            _ => {}
        }
        ModifierOp::Pending
    }

    fn set_item(&mut self, item: &ResourceLocationBuf, path: &str) -> ModifierOp {
        if is_air(item) {
            self.problems
                .push((path.to_owned(), LootProblem::SetItemAir));
            return ModifierOp::Unresolved;
        }
        if let Some(item) = self.lookup::<Item>(item.as_location()) {
            ModifierOp::SetItem(Kind(item.number()))
        } else {
            self.problems
                .push((path.to_owned(), LootProblem::UnknownItem(item.to_string())));
            ModifierOp::Unresolved
        }
    }

    fn enchanted_count_increase(
        &mut self,
        enchantment: &ResourceLocationBuf,
        count: &FloatProviderFile,
        limit: i32,
        path: &str,
    ) -> ModifierOp {
        let enchantment = self.enchantment(enchantment.as_location(), path);
        let slots = enchantment
            .and_then(|id| self.registries.registry::<EnchantmentFile>()?.get(id))
            .map(|file| equipment_slots(&file.slots))
            .unwrap_or_default();
        ModifierOp::EnchantedCountIncrease(CountIncrease {
            enchantment,
            slots,
            count: self.held_float(count),
            limit,
        })
    }

    fn set_attributes(&mut self, files: &[AttributeFile], replace: bool, path: &str) -> ModifierOp {
        let elements: Option<Box<[SetAttribute]>> = files
            .iter()
            .enumerate()
            .map(|(number, file)| self.set_attribute(file, &format!("{path}.modifiers[{number}]")))
            .collect();
        elements.map_or(ModifierOp::Unresolved, |elements| {
            ModifierOp::SetAttributes { elements, replace }
        })
    }

    fn set_attribute(&mut self, file: &AttributeFile, path: &str) -> Option<SetAttribute> {
        let amount = self.held_float(&file.amount);
        let attribute = self
            .lookup::<Attribute>(file.attribute.as_location())
            .and_then(|attribute| u16::try_from(attribute.index()).ok());
        let Some(attribute) = attribute else {
            let name = file.attribute.to_string();
            self.problems
                .push((path.to_owned(), LootProblem::UnknownAttribute(name)));
            return None;
        };
        let slots: Box<[SlotGroup]> = match &file.slot {
            SlotsFile::Many(groups) => groups.iter().copied().map(slot_group).collect(),
            SlotsFile::One(group) => Box::new([slot_group(*group)]),
        };
        Some(SetAttribute {
            attribute: AttributeId(attribute),
            id: file.id.clone(),
            amount,
            operation: match file.operation {
                AttributeOperation::Value => ModifierOperation::AddValue,
                AttributeOperation::MultipliedBase => ModifierOperation::AddMultipliedBase,
                AttributeOperation::MultipliedTotal => ModifierOperation::AddMultipliedTotal,
            },
            slots,
        })
    }

    fn filtered(
        &mut self,
        filter: &ItemPredicate<Named>,
        on_pass: Option<&ModifierFile<EntryFile>>,
        on_fail: Option<&ModifierFile<EntryFile>>,
        path: &str,
    ) -> ModifierOp {
        let filter = self.conditions.item_predicate(filter);
        let filter = self.hold(filter);
        self.take_problems(&format!("{path}.item_filter"));
        let on_pass = self.modifiers(on_pass, &format!("{path}.on_pass"));
        let on_fail = self.modifiers(on_fail, &format!("{path}.on_fail"));
        match filter {
            Some(filter) => ModifierOp::Filtered {
                filter: Box::new(filter),
                on_pass,
                on_fail,
            },
            None => ModifierOp::Unresolved,
        }
    }

    fn enchantment_set(&mut self, options: &KeySetFile, path: &str) -> Box<[EnchantmentId]> {
        let path = format!("{path}.options");
        match options {
            KeySetFile::Tag(TagName(name)) => {
                let tags = self.registries.tags::<Enchantment>();
                let members: Option<Box<[EnchantmentId]>> = tags.as_ref().and_then(|tags| {
                    let tag = tags.id(TagKey::new(name.as_location()))?;
                    Some(tags.members(tag).filter_map(enchantment_id).collect())
                });
                members.unwrap_or_else(|| {
                    self.problems
                        .push((path, LootProblem::UnknownTag(name.to_string())));
                    Box::new([])
                })
            }
            KeySetFile::Many(names) => names
                .iter()
                .filter_map(|name| self.enchantment(name.as_location(), &path))
                .filter_map(enchantment_id)
                .collect(),
            KeySetFile::One(name) => self
                .enchantment(name.as_location(), &path)
                .and_then(enchantment_id)
                .into_iter()
                .collect(),
        }
    }

    pub(crate) fn enchantment(
        &mut self,
        name: ResourceLocation<'_>,
        path: &str,
    ) -> Option<Id<Enchantment>> {
        let id = self.lookup::<Enchantment>(name);
        if id.is_none() {
            self.problems.push((
                path.to_owned(),
                LootProblem::UnknownEnchantment(name.to_string()),
            ));
        }
        id
    }
}

fn unresolved() -> Modifier {
    Modifier {
        condition: None,
        op: ModifierOp::Unresolved,
    }
}

fn bonus(formula: BonusFormula, enchantment: Option<Id<Enchantment>>) -> ModifierOp {
    match formula {
        BonusFormula::OreDrops { .. } => ModifierOp::OreDrops(enchantment),
        BonusFormula::UniformBonusCount { parameters } => ModifierOp::UniformBonus {
            enchantment,
            multiplier: parameters.bonus_multiplier,
        },
        BonusFormula::BinomialWithBonusCount { parameters } => ModifierOp::BinomialBonus {
            enchantment,
            extra: parameters.extra,
            probability: parameters.probability,
        },
    }
}

fn slot_group(group: EquipmentSlotGroup) -> SlotGroup {
    match group {
        EquipmentSlotGroup::Any => SlotGroup::Any,
        EquipmentSlotGroup::Mainhand => SlotGroup::Mainhand,
        EquipmentSlotGroup::Offhand => SlotGroup::Offhand,
        EquipmentSlotGroup::Hand => SlotGroup::Hand,
        EquipmentSlotGroup::Feet => SlotGroup::Feet,
        EquipmentSlotGroup::Legs => SlotGroup::Legs,
        EquipmentSlotGroup::Chest => SlotGroup::Chest,
        EquipmentSlotGroup::Head => SlotGroup::Head,
        EquipmentSlotGroup::Armor => SlotGroup::Armor,
        EquipmentSlotGroup::Body => SlotGroup::Body,
        EquipmentSlotGroup::Saddle => SlotGroup::Saddle,
    }
}

fn is_air(item: &ResourceLocationBuf) -> bool {
    item.namespace() == "minecraft" && item.path() == "air"
}

fn enchantment_id(id: Id<Enchantment>) -> Option<EnchantmentId> {
    u16::try_from(id.index()).ok().map(EnchantmentId)
}

fn index_of(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}
