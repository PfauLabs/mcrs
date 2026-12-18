use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_protocol_translation_core::Schema;

use crate::reports;

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn each_schema_carries_the_identity_of_its_reports() {
    assert_eq!(Schema::native().protocol(), VERSION.protocol_version);
    assert_eq!(Schema::native().release(), VERSION.id);
    for schema in Schema::all() {
        assert_eq!(Schema::of(schema.protocol()), Some(schema));
        let reports = &reports::of(schema).schema.reports;
        let print = schema.id().fingerprint;
        assert_eq!(hex(&print.packets), reports["packets.json"]);
        assert_eq!(hex(&print.registries), reports["registries.json"]);
        assert_eq!(hex(&print.blocks), reports["blocks.json"]);
    }
}
