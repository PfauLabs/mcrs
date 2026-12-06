use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;
use std::sync::Arc;

use crate::declaration::{Content, Declaration};
use crate::diagnostics::{Diagnostic, Diagnostics, Missing, Referrer};
use crate::origin::Origin;
use crate::registries::{Erased, Kind, Registries, Stage, Table};
use crate::registry::Names;
use crate::source::Source;
use crate::tags::TagTable;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    Full,
    Synced,
}

enum Value<'s> {
    Source(Source<'s>),
    Nothing,
    Absent(String),
}

pub struct Entry<'s> {
    name: ResourceLocationBuf,
    origin: Option<usize>,
    value: Value<'s>,
}

impl<'s> Entry<'s> {
    #[must_use]
    pub fn bare(name: ResourceLocationBuf, origin: Option<usize>) -> Self {
        Self {
            name,
            origin,
            value: Value::Nothing,
        }
    }

    #[must_use]
    pub fn sourced(name: ResourceLocationBuf, origin: Option<usize>, source: Source<'s>) -> Self {
        Self {
            name,
            origin,
            value: Value::Source(source),
        }
    }

    #[must_use]
    pub fn absent(
        name: ResourceLocationBuf,
        origin: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            name,
            origin,
            value: Value::Absent(message.into()),
        }
    }
}

#[derive(Clone, Copy)]
pub struct EntryTable<'a>(&'a Names);

impl EntryTable<'_> {
    #[must_use]
    pub fn count(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn number(&self, name: ResourceLocation<'_>) -> Option<u16> {
        self.0.number_of(name)
    }

    #[must_use]
    pub fn name(&self, number: u16) -> Option<&ResourceLocationBuf> {
        self.0.get(usize::from(number))
    }
}

#[derive(Debug, Default)]
pub struct TagFill {
    pub tags: Vec<(ResourceLocationBuf, Vec<u16>)>,
    pub skipped: Vec<Diagnostic>,
    pub failed: Vec<Diagnostic>,
    pub absent: Vec<Missing>,
}

pub trait RegistryInput<'s> {
    const COVERAGE: Coverage;

    fn entries(&mut self, declaration: &Declaration) -> Vec<Entry<'s>>;

    fn tags(&mut self, _declaration: &Declaration, _entries: EntryTable<'_>) -> TagFill {
        TagFill::default()
    }

    fn origins(&self, _stage: Stage) -> Vec<Origin> {
        Vec::new()
    }
}

pub struct RegistriesBuilder {
    declarations: Vec<Declaration>,
    previous: Option<Registries>,
}

impl RegistriesBuilder {
    pub fn new(declarations: Vec<Declaration>) -> Result<Self, Diagnostics> {
        check(&declarations)?;
        Ok(Self {
            declarations,
            previous: None,
        })
    }

    #[must_use]
    pub fn reload(previous: &Registries) -> Self {
        let declarations = (previous.tables())
            .map(|table| Declaration {
                key: table.key.clone(),
                stage: table.stage,
                kind: table.kind.clone(),
                names: Vec::new(),
            })
            .collect();
        Self {
            declarations,
            previous: Some(previous.clone()),
        }
    }

    #[must_use]
    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }

    #[must_use]
    pub fn previous(&self) -> Option<&Registries> {
        self.previous.as_ref()
    }

    pub fn build<'s, I: RegistryInput<'s>>(
        self,
        mut input: I,
    ) -> Result<(Registries, Diagnostics), Diagnostics> {
        let Self {
            mut declarations,
            previous,
        } = self;
        let world: Arc<[Origin]> = match &previous {
            Some(previous) => Arc::clone(&previous.world_origins),
            None => input.origins(Stage::World).into(),
        };
        let reload: Arc<[Origin]> = input.origins(Stage::Reloadable).into();
        let mut registries = Registries::new(Vec::new(), world, reload);
        let mut diagnostics = Diagnostics::default();
        for stage in Stage::ALL {
            let mut report = Report::default();
            let mut decoding = Vec::new();
            let origins = registries.origins(stage).len();
            for declaration in &mut declarations {
                if declaration.stage != stage {
                    continue;
                }
                let held = (previous.as_ref())
                    .and_then(|previous| previous.table(declaration.key.as_location()));
                let Some(filled) = fill(&mut input, declaration, held, origins, &mut report) else {
                    continue;
                };
                if let (Kind::Data(_), Some(sources)) = (&declaration.kind, filled.sources) {
                    decoding.push((declaration.key.clone(), sources));
                }
                registries.insert(Table {
                    key: declaration.key.clone(),
                    stage,
                    kind: declaration.kind.clone(),
                    names: filled.names,
                    tags: Arc::new(filled.tags),
                    registry: filled.kept,
                });
            }
            diagnostics.extend(report.skipped);
            diagnostics.extend(report.failed_tags);
            let mut errors = report.errors;
            if errors.is_empty() {
                let mut unresolved = report.unresolved;
                let decoded = decode(&mut registries, decoding, &mut unresolved, &mut errors);
                errors.extend(
                    (unresolved.into_iter())
                        .map(|(registry, missing)| Diagnostic::Unresolved { registry, missing }),
                );
                if errors.is_empty() {
                    errors = validate(&registries, &decoded, I::COVERAGE);
                }
            }
            if !errors.is_empty() {
                return Err(diagnostics.with_report(errors));
            }
        }
        let tables = (declarations.iter())
            .filter_map(|declaration| registries.table(declaration.key.as_location()).cloned())
            .collect();
        let (world, reload) = (registries.world_origins, registries.reload_origins);
        Ok((Registries::new(tables, world, reload), diagnostics))
    }
}

#[derive(Default)]
struct Report {
    skipped: Vec<Diagnostic>,
    failed_tags: Vec<Diagnostic>,
    unresolved: BTreeMap<ResourceLocationBuf, Vec<Missing>>,
    errors: Vec<Diagnostic>,
}

impl Report {
    fn names(
        &mut self,
        registry: &ResourceLocationBuf,
        names: Vec<ResourceLocationBuf>,
        origins: Vec<Option<usize>>,
    ) -> Option<Arc<Names>> {
        match Names::new(names, origins) {
            Ok(names) => Some(Arc::new(names)),
            Err(count) => {
                self.errors.push(Diagnostic::TooManyEntries {
                    registry: registry.clone(),
                    count,
                });
                None
            }
        }
    }

    fn tags(
        &mut self,
        registry: &ResourceLocationBuf,
        entries: usize,
        tags: Vec<(ResourceLocationBuf, Option<Vec<u16>>)>,
    ) -> Option<TagTable> {
        match TagTable::new(entries, tags) {
            Ok(tags) => Some(tags),
            Err(count) => {
                self.errors.push(Diagnostic::TooManyTags {
                    registry: registry.clone(),
                    count,
                });
                None
            }
        }
    }

    fn accept(
        &mut self,
        registry: &ResourceLocationBuf,
        entries: usize,
        fill: TagFill,
    ) -> Vec<(ResourceLocationBuf, Vec<u16>)> {
        self.skipped.extend(fill.skipped);
        self.failed_tags.extend(fill.failed);
        if !fill.absent.is_empty() {
            let missing = self.unresolved.entry(registry.clone()).or_default();
            missing.extend(fill.absent);
        }
        let mut tags = Vec::with_capacity(fill.tags.len());
        for (name, members) in fill.tags {
            match members
                .iter()
                .find(|&&member| usize::from(member) >= entries)
            {
                Some(member) => {
                    let message =
                        format!("the tag #{name} holds the member {member}, which is not an entry");
                    self.errors.push(Diagnostic::Declaration {
                        registry: registry.clone(),
                        message,
                    });
                }
                None => tags.push((name, members)),
            }
        }
        tags
    }
}

struct Filled<'s> {
    names: Arc<Names>,
    tags: TagTable,
    kept: Option<Erased>,
    sources: Option<Vec<Source<'s>>>,
}

fn check(declarations: &[Declaration]) -> Result<(), Diagnostics> {
    let mut errors = Vec::new();
    let mut keys = HashSet::new();
    let mut paths = HashSet::new();
    for declaration in declarations {
        let registry = declaration.key.clone();
        let message = if !keys.insert(registry.clone()) {
            "the registry is declared twice"
        } else if !paths.insert(registry.path().to_owned()) {
            "another registry is declared with the same path"
        } else if declaration.names.iter().collect::<HashSet<_>>().len() != declaration.names.len()
        {
            "an entry name is listed twice"
        } else {
            continue;
        };
        errors.push(Diagnostic::Declaration {
            registry,
            message: message.to_owned(),
        });
    }
    if errors.is_empty() {
        return Ok(());
    }
    Err(Diagnostics::default().with_report(errors))
}

fn fill<'s, I: RegistryInput<'s>>(
    input: &mut I,
    declaration: &mut Declaration,
    held: Option<&Table>,
    origins: usize,
    report: &mut Report,
) -> Option<Filled<'s>> {
    let kept = held.filter(|_| declaration.stage < Stage::Reloadable);
    let (names, registry, sources) = if let Some(table) = kept {
        (Arc::clone(&table.names), table.registry.clone(), None)
    } else {
        let entries = input.entries(declaration);
        let (names, sources) = collect(declaration, entries, origins, report)?;
        (names, None, sources)
    };
    let filled = input.tags(declaration, EntryTable(&names));
    let tags = report.accept(&declaration.key, names.len(), filled);
    let numbered = number(held.map(|table| &*table.tags), tags);
    Some(Filled {
        tags: report.tags(&declaration.key, names.len(), numbered)?,
        names,
        kept: registry,
        sources,
    })
}

type Collected<'s> = (Arc<Names>, Option<Vec<Source<'s>>>);

fn collect<'s>(
    declaration: &mut Declaration,
    entries: Vec<Entry<'s>>,
    origins: usize,
    report: &mut Report,
) -> Option<Collected<'s>> {
    let key = &declaration.key;
    let data = declaration.content() == Content::Data;
    let mut names = mem::take(&mut declaration.names);
    let mut listed: Vec<Option<usize>> = vec![None; names.len()];
    let mut seen: HashSet<ResourceLocationBuf> = names.iter().cloned().collect();
    let mut sources = Vec::with_capacity(entries.len());
    for entry in entries {
        let Entry {
            name,
            origin,
            value,
        } = entry;
        if !seen.insert(name.clone()) {
            let error = Diagnostic::entry(key, &name, "the entry is sent twice");
            report.errors.push(error);
            continue;
        }
        if origin.is_some_and(|at| at >= origins) {
            let message = "the origin is not in the origin list of the stage";
            report.errors.push(Diagnostic::entry(key, &name, message));
            continue;
        }
        if data {
            match value {
                Value::Source(source) => sources.push(source),
                Value::Absent(message) => {
                    report.errors.push(Diagnostic::entry(key, &name, message));
                }
                Value::Nothing => {
                    let message = "the entry has no value";
                    report.errors.push(Diagnostic::entry(key, &name, message));
                }
            }
        }
        names.push(name);
        listed.push(origin);
    }
    if listed.iter().all(Option::is_none) {
        listed.clear();
    }
    let names = report.names(key, names, listed)?;
    Some((names, data.then_some(sources)))
}

fn number(
    previous: Option<&TagTable>,
    tags: Vec<(ResourceLocationBuf, Vec<u16>)>,
) -> Vec<(ResourceLocationBuf, Option<Vec<u16>>)> {
    let Some(previous) = previous else {
        return (tags.into_iter())
            .map(|(name, members)| (name, Some(members)))
            .collect();
    };
    let index: HashMap<ResourceLocationBuf, usize> = (tags.iter().enumerate())
        .map(|(at, (name, _))| (name.clone(), at))
        .collect();
    let mut slots: Vec<Option<(ResourceLocationBuf, Vec<u16>)>> =
        tags.into_iter().map(Some).collect();
    let mut numbered = Vec::with_capacity(slots.len());
    for name in previous.names() {
        let members = (index.get(name))
            .and_then(|&at| slots.get_mut(at)?.take())
            .map(|(_, members)| members);
        numbered.push((name.clone(), members));
    }
    numbered.extend((slots.into_iter().flatten()).map(|(name, members)| (name, Some(members))));
    numbered
}

fn origin_id(registries: &Registries, stage: Stage, origin: Option<usize>) -> Option<String> {
    let origin = registries.origins(stage).get(origin?)?;
    Some(origin.id().to_owned())
}

fn decode(
    registries: &mut Registries,
    decoding: Vec<(ResourceLocationBuf, Vec<Source<'_>>)>,
    unresolved: &mut BTreeMap<ResourceLocationBuf, Vec<Missing>>,
    errors: &mut Vec<Diagnostic>,
) -> Vec<ResourceLocationBuf> {
    let mut built = Vec::new();
    for (key, sources) in decoding {
        let Some(table) = registries.table(key.as_location()) else {
            continue;
        };
        let Kind::Data(codec) = &table.kind else {
            continue;
        };
        let files: Vec<Option<&str>> = sources.iter().map(Source::file).collect();
        let failures = match codec.decode(&table.names, sources, registries) {
            Ok(registry) => {
                built.push((key, registry));
                continue;
            }
            Err(failures) => failures,
        };
        for (at, error) in failures {
            let number = u16::try_from(at).ok();
            let Some(entry) = number.and_then(|number| table.names.get(usize::from(number))) else {
                continue;
            };
            let missing = error.missing_ref().filter(|missing| {
                (registries.table(missing.registry.as_location()))
                    .is_some_and(|t| t.stage == table.stage)
            });
            if let Some(missing) = missing {
                unresolved
                    .entry(missing.registry.clone())
                    .or_default()
                    .push(Missing {
                        name: missing.name.clone(),
                        tag: missing.tag,
                        referrer: Referrer::Entry {
                            registry: key.clone(),
                            entry: entry.clone(),
                        },
                    });
                continue;
            }
            let origin = number.and_then(|number| table.names.origin(number));
            errors.push(Diagnostic::Entry {
                registry: key.clone(),
                entry: entry.clone(),
                pack: origin_id(registries, table.stage, origin),
                file: files.get(at).copied().flatten().map(str::to_owned),
                field: error.path().map(str::to_owned),
                message: error.message().to_owned(),
            });
        }
    }
    built
        .into_iter()
        .filter_map(|(key, registry)| {
            registries.table_mut(key.as_location())?.registry = Some(registry);
            Some(key)
        })
        .collect()
}

fn validate(
    registries: &Registries,
    decoded: &[ResourceLocationBuf],
    coverage: Coverage,
) -> Vec<Diagnostic> {
    let received = coverage == Coverage::Synced;
    let mut errors = Vec::new();
    for key in decoded {
        let Some(table) = registries.table(key.as_location()) else {
            continue;
        };
        let (Kind::Data(codec), Some(registry)) = (&table.kind, &table.registry) else {
            continue;
        };
        if codec.non_empty() && (!received || codec.synced()) && table.names.is_empty() {
            errors.push(Diagnostic::EmptyRegistry {
                registry: key.clone(),
            });
            continue;
        }
        if received {
            continue;
        }
        for (at, message) in codec.validate(registry, registries) {
            let number = u16::try_from(at).ok();
            let entry = number.and_then(|number| table.names.get(usize::from(number)));
            errors.push(match entry {
                Some(entry) => Diagnostic::Entry {
                    registry: key.clone(),
                    entry: entry.clone(),
                    pack: origin_id(
                        registries,
                        table.stage,
                        number.and_then(|number| table.names.origin(number)),
                    ),
                    file: None,
                    field: None,
                    message,
                },
                None => Diagnostic::Declaration {
                    registry: key.clone(),
                    message: format!("the validator names entry {at}, which is absent: {message}"),
                },
            });
        }
    }
    errors
}
