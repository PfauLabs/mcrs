use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_fixtures::ReportNames;
use mcrs_minecraft_item_stack_fixtures::report_names;
use mcrs_minecraft_item_table::DefinitionFile;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::bake;
use mcrs_minecraft_resource::ResourceLocation;

const ASSETS: &str = concat!(env!("MCRS_WORKSPACE_ROOT"), "/assets/mcrs");

pub(crate) struct Corpus {
    pub(crate) items: ItemTable,
    pub(crate) names: &'static ReportNames,
}

impl Corpus {
    pub(crate) fn stack(&self, item: &str) -> ItemStack {
        let name = ResourceLocation::read(item).expect("an item name is an identifier");
        let id = self
            .items
            .id(NameTable::Item, name)
            .expect("the item is defined");
        ItemStack::new(Kind(id), Count::new(1).expect("a count above 0"))
    }
}

pub(crate) static CORPUS: LazyLock<Corpus> = LazyLock::new(|| {
    let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(Path::new(ASSETS).join("item_definition"))
        .expect("the item definitions are in the assets")
        .map(|entry| {
            let path = entry.expect("the directory entry is readable").path();
            let bytes = fs::read(&path).expect("the definition is readable");
            (path.display().to_string(), bytes)
        })
        .collect();
    files.sort();
    let names = report_names().expect("the report names load");
    let items = bake(
        files
            .iter()
            .map(|(name, bytes)| DefinitionFile { name, bytes }),
        names,
    )
    .expect("the item definitions bake")
    .table;
    Corpus { items, names }
});
