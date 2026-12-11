use crate::scope::{self, Head};
use crate::source;
use std::path::Path;
use syn::visit::{self, Visit};
use syn::{Attribute, Item, ItemFn, ItemImpl, ItemMod};

pub(crate) const MARKED: [&str; 3] = [
    "crates/**/src/*_keys.rs",
    "crates/**/mcrs_minecraft_keys/src/**",
    "crates/**/mcrs_minecraft_registry_catalog/src/**",
];

pub(crate) const GENERATE: [&str; 4] = ["run", "--locked", "-p", "mcrs_minecraft_keys_generator"];

fn segment_matches(glob: &str, segment: &str) -> bool {
    match glob.strip_prefix('*') {
        Some("") => !segment.is_empty(),
        Some(suffix) => segment.len() > suffix.len() && segment.ends_with(suffix),
        None => glob == segment,
    }
}

fn segments_match(glob: &[&str], path: &[&str]) -> bool {
    match glob.split_first() {
        None => path.is_empty(),
        Some((&"**", [])) => !path.is_empty(),
        Some((&"**", rest)) => (0..=path.len())
            .filter_map(|skipped| path.get(skipped..))
            .any(|tail| segments_match(rest, tail)),
        Some((glob, rest)) => path.split_first().is_some_and(|(segment, tail)| {
            segment_matches(glob, segment) && segments_match(rest, tail)
        }),
    }
}

fn matches(glob: &str, path: &str) -> bool {
    let glob: Vec<&str> = glob.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    segments_match(&glob, &path)
}

pub(crate) fn is_marked(path: &str) -> bool {
    MARKED.iter().any(|glob| matches(glob, path))
}

pub(crate) fn regenerates(paths: &[String]) -> bool {
    paths.iter().any(|path| {
        is_marked(path)
            || path.starts_with("assets/mcrs/reports/")
            || path.starts_with("assets/mcrs/registry_definition/")
            || path.starts_with("tools/mcrs_minecraft_keys_generator/")
            || path.starts_with("tools/mcrs_minecraft_reports/")
            || path == "Cargo.lock"
            || path == "Cargo.toml"
            || path.ends_with("/Cargo.toml")
    })
}

fn dirty(repo: &Path) -> Result<Vec<String>, String> {
    let status = crate::git::text(repo, &["status", "--porcelain", "--untracked-files=all"])
        .map_err(|e| e.to_string())?;
    Ok(status
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

struct Marked {
    count: usize,
    foreign: Vec<String>,
}

fn marked(repo: &Path, head: &Head) -> Result<Marked, String> {
    let marked: Vec<String> = scope::tracked(repo, head)?
        .into_iter()
        .filter(|path| is_marked(path))
        .collect();
    let mut foreign: Vec<String> = marked
        .iter()
        .filter(|path| !path.ends_with(".rs"))
        .map(|path| format!("{path}: the key generator writes only .rs files here"))
        .collect();
    foreign.sort();
    Ok(Marked {
        count: marked.len(),
        foreign,
    })
}

fn failure(condition: &str, lines: &[String], fix: &str) -> String {
    let mut text = vec![condition.to_owned()];
    text.extend(lines.iter().cloned());
    text.push(format!("fix: {fix}"));
    text.join("\n")
}

pub(crate) fn check(
    repo: &Path,
    head: &Head,
    changed: &[String],
    generate: impl FnOnce() -> Result<bool, String>,
) -> Result<String, String> {
    if !regenerates(changed) {
        return Ok("no generator input or output changed; not regenerated".to_owned());
    }
    let marked = marked(repo, head)?;
    if !marked.foreign.is_empty() {
        return Err(failure(
            "these files sit under the key paths but the generator did not write them:",
            &marked.foreign,
            "only cargo run -p mcrs_minecraft_keys_generator writes the src/*_keys.rs files of a crate and the src directories of mcrs_minecraft_keys and mcrs_minecraft_registry_catalog; rename hand-written files or move them out",
        ));
    }
    let before = dirty(repo)?;
    if !before.is_empty() {
        return Err(failure(
            "the worktree differs from the commit, and the generator would overwrite or delete these files:",
            &before,
            "commit or stash them, then run the check again",
        ));
    }
    if !generate()? {
        return Err("the key generator failed; fix the errors above".to_owned());
    }
    let after = dirty(repo)?;
    if !after.is_empty() {
        return Err(failure(
            "regenerating the key sources changed what the commit holds:",
            &after,
            "run cargo run -p mcrs_minecraft_keys_generator and commit what it writes; never edit a generated source by hand",
        ));
    }
    Ok(format!(
        "{} marked files; regenerating the key sources changed nothing",
        marked.count
    ))
}

const TEST_DIRECTORIES: [&str; 2] = ["tests", "benches"];

pub(crate) enum Selection<'a> {
    Every,
    Changed(&'a [String]),
}

fn is_test_path(path: &str) -> bool {
    path.split('/')
        .any(|segment| TEST_DIRECTORIES.contains(&segment))
}

fn is_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr.meta.require_list().is_ok_and(|list| {
                list.tokens
                    .clone()
                    .into_iter()
                    .any(|t| t.to_string() == "test")
            })
    })
}

fn is_registered(item: &ItemImpl) -> bool {
    item.trait_
        .as_ref()
        .and_then(|(_, path, _)| path.segments.last())
        .is_some_and(|segment| segment.ident == "Registered")
}

#[derive(Default)]
struct Impls(Vec<usize>);

impl<'ast> Visit<'ast> for Impls {
    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if !is_cfg_test(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }

    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        if !is_cfg_test(&item.attrs) {
            visit::visit_item_fn(self, item);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast ItemImpl) {
        if is_cfg_test(&item.attrs) {
            return;
        }
        if is_registered(item) {
            self.0.push(source::line(item.impl_token.span));
        }
        visit::visit_item_impl(self, item);
    }
}

fn defines_static_registry(file: &syn::File) -> bool {
    file.items.iter().any(|item| {
        matches!(item, Item::Macro(item) if item.mac.path.segments.last()
            .is_some_and(|segment| segment.ident == "static_registry"))
    })
}

fn hand_written_impls(path: &str, text: &str) -> Result<Vec<usize>, String> {
    if is_marked(path) || is_test_path(path) || !text.contains("Registered") {
        return Ok(Vec::new());
    }
    let file = source::parse(path, text)?;
    if defines_static_registry(&file) {
        return Ok(Vec::new());
    }
    let mut impls = Impls::default();
    impls.visit_file(&file);
    Ok(impls.0)
}

fn registry_model_paths(
    repo: &Path,
    head: &Head,
    selection: &Selection,
) -> Result<Vec<String>, String> {
    let mut rust = source::rust_files(repo, head)?;
    if let Selection::Changed(changed) = selection {
        rust.retain(|path| changed.contains(path));
    }
    Ok(rust)
}

pub(crate) fn check_registry_model(
    repo: &Path,
    head: &Head,
    selection: &Selection,
) -> Result<String, String> {
    let paths = registry_model_paths(repo, head, selection)?;
    let files = source::read_files(repo, head, &paths)?;
    let mut found = Vec::new();
    for (path, text) in &files {
        for line in hand_written_impls(path, text)? {
            found.push(format!("{path}:{line}: impl Registered written by hand"));
        }
    }
    if found.is_empty() {
        return Ok(format!(
            "{} files; no registry identity written by hand",
            files.len()
        ));
    }
    found.insert(
        0,
        "these files implement Registered, and the key generator did not write them:".to_owned(),
    );
    found.push(
        "fix: give the registry a Marker row in tools/mcrs_minecraft_keys_generator/src/owners.rs, run cargo run -p mcrs_minecraft_keys_generator, and implement RegistryValue for the value type"
            .to_owned(),
    );
    Err(found.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::tests::Repo;
    use std::cell::Cell;

    #[test]
    fn a_change_reaches_the_generator_only_through_its_inputs_and_outputs() {
        let rows = [
            (
                "crates/data/block/mcrs_minecraft_block/src/block_keys.rs",
                true,
            ),
            (
                "crates/data/block/mcrs_minecraft_block/src/registry_keys.rs",
                true,
            ),
            ("crates/data/registry/mcrs_minecraft_keys/src/lib.rs", true),
            (
                "crates/data/registry/mcrs_minecraft_registry_catalog/src/lib.rs",
                true,
            ),
            ("assets/mcrs/reports/names.json", true),
            ("assets/mcrs/registry_definition/potion.json", true),
            ("tools/mcrs_minecraft_keys_generator/src/owners.rs", true),
            ("tools/mcrs_minecraft_reports/src/names.rs", true),
            ("Cargo.lock", true),
            ("Cargo.toml", true),
            (
                "crates/engine/world/mcrs_minecraft_engine_world/Cargo.toml",
                true,
            ),
            ("crates/data/block/mcrs_minecraft_block/src/lib.rs", false),
            ("crates/data/block/mcrs_minecraft_block/src/keys.rs", false),
            ("crates/a/b/src/x_keys.rs", true),
            ("crates/a/src/_keys.rs", false),
            ("crates/a/src/keys/x.rs", false),
            ("crates/data/registry/mcrs_minecraft_keys/README.md", false),
            ("assets/mcrs/reports_old/x.json", false),
            (
                "tools/mcrs_minecraft_keys_generator_extra/src/lib.rs",
                false,
            ),
            ("tools/mcrs_minecraft_update/src/main.rs", false),
            ("docs/Cargo.toml.md", false),
            ("README.md", false),
        ];
        for (path, expected) in rows {
            assert_eq!(regenerates(&[path.to_owned()]), expected, "{path}");
        }
        assert!(!regenerates(&[]));
    }

    #[test]
    fn the_marked_paths_are_the_ones_gitattributes_and_coderabbit_mark() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let attributes = std::fs::read_to_string(root.join(".gitattributes")).unwrap();
        let coderabbit = std::fs::read_to_string(root.join(".coderabbit.yaml")).unwrap();
        for glob in MARKED {
            let line = format!("{glob} linguist-generated");
            assert!(
                attributes.lines().any(|l| l == line),
                "{glob}: .gitattributes"
            );
            let entry = format!("- \"!{glob}\"");
            assert!(
                coderabbit.lines().any(|l| l.trim() == entry),
                "{glob}: .coderabbit.yaml"
            );
        }
    }

    #[test]
    fn only_rs_files_may_sit_under_the_marked_paths() {
        let repo = Repo::new("keys-foreign");
        repo.init();
        repo.write("crates/a/src/registry_keys.rs", "pub const A: u8 = 1;\n");
        repo.write(
            "crates/data/registry/mcrs_minecraft_keys/src/data.json",
            "{}\n",
        );
        repo.write(
            "crates/data/registry/mcrs_minecraft_keys/src/lib.rs",
            "pub const A: u8 = 1;\n",
        );
        repo.write("crates/a/src/notes.txt", "notes\n");
        repo.commit("base");

        let found = marked(&repo.0, &Head::Commit(repo.sha())).unwrap();
        let paths: Vec<&str> = found
            .foreign
            .iter()
            .map(|line| line.split(": ").next().unwrap())
            .collect();
        assert_eq!(found.count, 3);
        assert_eq!(
            paths,
            ["crates/data/registry/mcrs_minecraft_keys/src/data.json"]
        );
    }

    struct Row {
        name: &'static str,
        untracked_before: Option<&'static str>,
        written: Option<&'static str>,
        generator_succeeds: bool,
        passes: bool,
        fragment: &'static str,
        runs: bool,
    }

    #[test]
    fn regeneration_refuses_a_dirty_worktree_and_fails_on_anything_it_leaves_behind() {
        const GENERATED: &str = "crates/x/src/registry_keys.rs";
        let rows = [
            Row {
                name: "an untracked file before the run",
                untracked_before: Some("crates/x/src/draft_keys.rs"),
                written: None,
                generator_succeeds: true,
                passes: false,
                fragment: "?? crates/x/src/draft_keys.rs",
                runs: false,
            },
            Row {
                name: "a file the generator leaves untracked",
                untracked_before: None,
                written: Some("crates/x/src/new_keys.rs"),
                generator_succeeds: true,
                passes: false,
                fragment: "?? crates/x/src/new_keys.rs",
                runs: true,
            },
            Row {
                name: "a generator that exits non-zero without writing",
                untracked_before: None,
                written: None,
                generator_succeeds: false,
                passes: false,
                fragment: "the key generator failed",
                runs: true,
            },
            Row {
                name: "a generator that writes nothing",
                untracked_before: None,
                written: None,
                generator_succeeds: true,
                passes: true,
                fragment: "changed nothing",
                runs: true,
            },
        ];
        for row in rows {
            let repo = Repo::new("keys-tree");
            repo.init();
            repo.write(GENERATED, "pub const A: u8 = 1;\n");
            repo.commit("base");
            if let Some(path) = row.untracked_before {
                repo.write(path, "// draft\n");
            }
            let ran = Cell::new(false);
            let outcome = check(
                &repo.0,
                &Head::Commit(repo.sha()),
                &[GENERATED.to_owned()],
                || {
                    ran.set(true);
                    if let Some(path) = row.written {
                        repo.write(path, "// new\n");
                    }
                    Ok(row.generator_succeeds)
                },
            );
            assert_eq!(ran.get(), row.runs, "{}", row.name);
            let (verdict, text) = match &outcome {
                Ok(text) => (true, text),
                Err(text) => (false, text),
            };
            assert_eq!(verdict, row.passes, "{}: {text}", row.name);
            assert!(text.contains(row.fragment), "{}: {text}", row.name);
        }
    }

    const GENERATED: &str = "crates/data/x/mcrs_minecraft_x/src/registry_keys.rs";
    const WRITTEN: &str = "crates/data/x/mcrs_minecraft_x/src/thing.rs";
    const IMPL: &str =
        "impl Registered for Thing {\n    const REGISTRY: RegistryKey<Self> = KEY;\n}\n";

    fn found(path: &str, text: &str) -> Vec<usize> {
        hand_written_impls(path, text).unwrap()
    }

    #[test]
    fn an_impl_is_rejected_outside_a_generated_file_and_test_code() {
        let in_test_module = format!("#[cfg(test)]\nmod tests {{\n{IMPL}}}\n");
        let in_test_function = format!("#[cfg(test)]\nfn fixture() {{\n{IMPL}}}\n");
        let with_registry = format!("static_registry! {{\n    pub enum Thing;\n}}\n{IMPL}");
        let by_path = "impl mcrs_minecraft_resource::Registered for Thing {}\n".to_owned();
        let rows = [
            (WRITTEN, IMPL.to_owned(), vec![1]),
            (WRITTEN, by_path, vec![1]),
            (WRITTEN, format!("fn a() {{}}\n{IMPL}"), vec![2]),
            (GENERATED, IMPL.to_owned(), vec![]),
            ("crates/x/tests/it/support.rs", IMPL.to_owned(), vec![]),
            (WRITTEN, in_test_module, vec![]),
            (WRITTEN, in_test_function, vec![]),
            (WRITTEN, with_registry, vec![]),
            (
                WRITTEN,
                "impl RegistryValue for Thing {}\n".to_owned(),
                vec![],
            ),
        ];
        for (path, text, expected) in rows {
            assert_eq!(found(path, &text), expected, "{path}: {text}");
        }
    }
}
