use mcrs_minecraft_fixtures::workspace_root;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_reports::Names;
use mcrs_minecraft_reports::ReportError;
use mcrs_minecraft_reports::registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;
use thiserror::Error;
static REPORT_NAMES: LazyLock<Result<ReportNames, ReportNamesError>> =
    LazyLock::new(ReportNames::read);

#[derive(Debug, Error)]
pub enum ReportNamesError {
    #[error("no ancestor of the working directory holds assets/minecraft/version.json")]
    NoWorkspace,
    #[error("registries.json is unusable: {0}")]
    Registries(ReportError),
    #[error("names.json is unusable: {0}")]
    Names(ReportError),
    #[error("{registry} has no order: {source}")]
    Order {
        registry: String,
        source: ReportError,
    },
    #[error("{name} is not a location")]
    NotALocation { name: String },
}

pub struct ReportNames {
    tables: Vec<ReportTable>,
}

struct ReportTable {
    table: NameTable,
    entries: Vec<ResourceLocationBuf>,
    tags: Vec<ResourceLocationBuf>,
}

pub fn report_names() -> Result<&'static ReportNames, &'static ReportNamesError> {
    REPORT_NAMES.as_ref()
}

fn locations<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<ResourceLocationBuf>, ReportNamesError> {
    names
        .into_iter()
        .map(|name| {
            ResourceLocationBuf::read(name).map_err(|_| ReportNamesError::NotALocation {
                name: name.to_owned(),
            })
        })
        .collect()
}

fn position(names: &[ResourceLocationBuf], name: ResourceLocation<'_>) -> Option<u16> {
    let index = names.iter().position(|known| known.as_location() == name)?;
    u16::try_from(index).ok()
}

fn listed<'a>(
    lists: &'a BTreeMap<String, BTreeSet<String>>,
    key: &str,
) -> impl Iterator<Item = &'a str> {
    lists.get(key).into_iter().flatten().map(String::as_str)
}

impl ReportNames {
    fn read() -> Result<Self, ReportNamesError> {
        let root = workspace_root()
            .ok_or(ReportNamesError::NoWorkspace)?
            .join("assets/mcrs/reports");
        let report = registries::read(&root.join("registries.json"))
            .map_err(ReportNamesError::Registries)?;
        let names = Names::read(&root.join("names.json")).map_err(ReportNamesError::Names)?;
        let tables = NameTable::ALL
            .iter()
            .map(|&table| {
                let key = table.registry().to_string();
                let entries = match report.get(&key) {
                    Some(_) => {
                        locations(registries::ordered(&report, &key).map_err(|source| {
                            ReportNamesError::Order {
                                registry: key.clone(),
                                source,
                            }
                        })?)?
                    }
                    None => locations(listed(&names.entries, &key))?,
                };
                let tags = locations(listed(&names.tags, &key))?;
                Ok(ReportTable {
                    table,
                    entries,
                    tags,
                })
            })
            .collect::<Result<_, ReportNamesError>>()?;
        Ok(Self { tables })
    }

    fn table(&self, table: NameTable) -> Option<&ReportTable> {
        self.tables.iter().find(|report| report.table == table)
    }

    #[must_use]
    pub fn differences(&self, lookup: &impl NameLookup) -> Vec<String> {
        let mut differences = Vec::new();
        for report in &self.tables {
            let registry = report.table.registry();
            if lookup.name(report.table, 0).is_none() {
                differences.push(format!("{registry}: no entry"));
            }
            for tag in &report.tags {
                let name = tag.as_location();
                let id = lookup.tag_id(report.table, name);
                let named = id.and_then(|id| lookup.tag_name(report.table, id));
                if named != Some(name) {
                    differences.push(format!(
                        "{registry}: the tag {name} gives {id:?} and {named:?}"
                    ));
                }
            }
        }
        differences
    }
}

impl NameLookup for ReportNames {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        position(&self.table(table)?.entries, name)
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        Some(
            self.table(table)?
                .entries
                .get(usize::from(id))?
                .as_location(),
        )
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        position(&self.table(table)?.tags, name)
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        Some(self.table(table)?.tags.get(usize::from(id))?.as_location())
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}
