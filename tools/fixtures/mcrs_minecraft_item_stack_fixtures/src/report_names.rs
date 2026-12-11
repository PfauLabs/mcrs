use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_reports::Names;
use mcrs_minecraft_reports::registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;

const REPORTS: &str = concat!(env!("MCRS_WORKSPACE_ROOT"), "/assets/mcrs/reports");

static REPORT_NAMES: LazyLock<Result<ReportNames, String>> = LazyLock::new(ReportNames::read);

pub struct ReportNames {
    tables: Vec<ReportTable>,
}

struct ReportTable {
    table: NameTable,
    entries: Vec<ResourceLocationBuf>,
    tags: Vec<ResourceLocationBuf>,
}

pub fn report_names() -> Result<&'static ReportNames, &'static str> {
    REPORT_NAMES.as_ref().map_err(String::as_str)
}

fn locations<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<ResourceLocationBuf>, String> {
    names
        .into_iter()
        .map(|name| {
            ResourceLocationBuf::read(name).map_err(|_| format!("{name} is not a location"))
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
    fn read() -> Result<Self, String> {
        let root = Path::new(REPORTS);
        let report = registries::read(&root.join("registries.json"))
            .map_err(|error| format!("registries.json is unusable: {error}"))?;
        let names = Names::read(&root.join("names.json"))
            .map_err(|error| format!("names.json is unusable: {error}"))?;
        let tables = NameTable::ALL
            .iter()
            .map(|&table| {
                let key = table.registry().to_string();
                let entries = match report.get(&key) {
                    Some(_) => locations(
                        registries::ordered(&report, &key)
                            .map_err(|error| format!("{key} has no order: {error}"))?,
                    )?,
                    None => locations(listed(&names.entries, &key))?,
                };
                let tags = locations(listed(&names.tags, &key))?;
                Ok(ReportTable {
                    table,
                    entries,
                    tags,
                })
            })
            .collect::<Result<_, String>>()?;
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
}
