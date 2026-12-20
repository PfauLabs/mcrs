use std::collections::BTreeMap;
use std::sync::LazyLock;

use mcrs_minecraft_protocol_translation_core::Schema;

use crate::assets::read;

type Names = BTreeMap<String, Vec<String>>;

const FILES: [&str; 2] = ["packets.json", "registries.json"];

static NAMES: LazyLock<BTreeMap<&str, Vec<Names>>> = LazyLock::new(|| {
    FILES
        .into_iter()
        .map(|file| {
            let names = Schema::all()
                .map(|schema| read(schema.protocol(), file))
                .collect();
            (file, names)
        })
        .collect()
});

pub fn of(schema: Schema, file: &str) -> &'static Names {
    let index = Schema::all().position(|other| other == schema).unwrap();
    &NAMES[file][index]
}
