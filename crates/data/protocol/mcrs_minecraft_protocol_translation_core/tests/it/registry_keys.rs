use std::collections::BTreeMap;
use std::sync::LazyLock;

use mcrs_minecraft_protocol_translation_core::Schema;

use crate::assets::read;

type Names = BTreeMap<String, Vec<String>>;

static NAMES: LazyLock<Vec<Names>> = LazyLock::new(|| {
    Schema::all()
        .map(|schema| read(schema.protocol(), "registries.json"))
        .collect()
});

pub fn of(schema: Schema) -> &'static Names {
    let index = Schema::all().position(|other| other == schema).unwrap();
    &NAMES[index]
}
