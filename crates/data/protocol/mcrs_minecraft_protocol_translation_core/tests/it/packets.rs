use mcrs_minecraft_protocol::table::TABLES;
use mcrs_minecraft_protocol_translation_core::Domain;
use mcrs_minecraft_protocol_translation_core::Plan;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_minecraft_protocol_translation_core::TranslateError;

use crate::reports;
use crate::wire_names;

fn expected(
    names: &[impl AsRef<str>],
    name: &str,
    domain: Domain,
    id: u32,
) -> Result<i32, TranslateError> {
    names
        .iter()
        .position(|other| bare(other.as_ref()) == bare(name))
        .map(|row| i32::try_from(row).unwrap())
        .ok_or(TranslateError::MissingMapping { domain, id })
}

fn bare(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

#[test]
fn packet_ids_of_every_schema_renumber_by_name_onto_the_native_tables() {
    let native = Schema::native();
    for table in TABLES {
        let domain = Domain::Packets(table.state, table.side);
        for schema in Schema::all() {
            let key = reports::packet_table(table.state, table.side);
            let names = &wire_names::of(schema, "packets.json")[&key];
            let up = Plan::new(schema, native, table.state, table.side).unwrap();
            for (row, name) in names.iter().enumerate() {
                let id = u32::try_from(row).unwrap();
                let renumbered = up.renumber(i32::try_from(row).unwrap());
                assert_eq!(
                    renumbered,
                    expected(table.names, name, domain, id),
                    "{key} {name} of {schema:?}"
                );
            }
            let down = Plan::new(native, schema, table.state, table.side).unwrap();
            for (row, name) in table.names.iter().enumerate() {
                let id = u32::try_from(row).unwrap();
                let renumbered = down.renumber(i32::try_from(row).unwrap());
                assert_eq!(
                    renumbered,
                    expected(names, name, domain, id),
                    "{key} {name} to {schema:?}"
                );
            }
        }
    }
}
