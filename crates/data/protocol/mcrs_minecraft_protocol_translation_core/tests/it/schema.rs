use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_protocol_translation_core::Schema;

#[test]
fn each_schema_is_found_by_its_protocol() {
    assert_eq!(Schema::native().protocol(), VERSION.protocol_version);
    for schema in Schema::all() {
        assert_eq!(Schema::of(schema.protocol()), Some(schema));
    }
}
