use mcrs_minecraft_worldgen_builtin as builtin;

use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt_serde::{DEFAULT_INFLATE_LIMIT, from_gzip};
use mcrs_minecraft_worldgen_feature::template::Template;

#[test]
fn a_path_outside_the_built_in_folders_is_not_served() {
    assert_eq!(
        builtin::asset("minecraft/worldgen/structure/igloo.json"),
        None
    );
    assert_eq!(
        builtin::asset("minecraft/worldgen/noise/no_such_noise.json"),
        None
    );
    assert_eq!(
        builtin::asset("minecraft/worldgen/template_pool/empty.json"),
        None
    );
}

fn templates_read_back_from_the_bytes_they_are_served_as(count: usize) {
    let built = builtin::templates().unwrap();
    assert_eq!(built.len(), 483);
    let listed = builtin::template_paths("minecraft/structure");
    assert_eq!(listed.len(), built.len());
    for (id, template) in built.into_iter().take(count) {
        let path = format!("minecraft/structure/{}.nbt", id.path());
        assert!(listed.contains(&path), "{path} is not listed");
        let bytes = builtin::asset(&path).unwrap_or_else(|| panic!("{path} is not served"));
        let read: Template =
            from_gzip(&*bytes, DEFAULT_INFLATE_LIMIT, &mut Budget::unlimited()).unwrap();
        assert_eq!(read, template, "{path}");
    }
    assert!(builtin::asset("minecraft/structure/igloo/top.nbt").is_none());
}

#[test]
fn a_template_reads_back_from_the_bytes_it_is_served_as() {
    templates_read_back_from_the_bytes_they_are_served_as(5);
}
