#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "an application has no caller to return an error to"
)]
#![expect(
    clippy::disallowed_types,
    reason = "the update tool parses the game's JSON reports as they come"
)]
#![cfg_attr(
    test,
    expect(clippy::disallowed_macros, reason = "test input is written as JSON")
)]

use mcrs_minecraft_fixtures::workspace_root;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use mcrs_minecraft_client_jar::{RELEASE, official_dir};
use mcrs_minecraft_reports::{Datapack, Names, registries};

use crate::error::UpdateError;

mod bedrock;
mod block_entity_assets;
mod blocks;
mod corpus;
mod creative_tabs;
mod definitions;
mod entity_sizes;
mod error;
mod fixtures;
mod generator;
mod names;
mod registry_diff;
mod release;
#[cfg(test)]
mod testing;
mod translation;

const USAGE: &str = "\
usage: mcrs_minecraft_update <version id> [--allow-dirty] [--diff-out <directory>]
       mcrs_minecraft_update recapture <fixture name | --all>
       mcrs_minecraft_update names
       mcrs_minecraft_update creative-tabs
       mcrs_minecraft_update block-entities [--check]
       mcrs_minecraft_update entity-sizes
       mcrs_minecraft_update bedrock <tag>
       mcrs_minecraft_update reports <version id> --out <directory>
       mcrs_minecraft_update translation <version id>...

Writes assets/minecraft/version.json from the client jar of the version, writes the client jar
descriptor, runs the data generator and dumps the block, item and game rule definitions, stops
if the block definitions disagree with the blocks report of the generator, then replaces the
reports in assets/mcrs/reports and assets/mcrs/block_definition, assets/mcrs/item_definition
and assets/mcrs/registry_definition. The
blocks report is checked and not stored. The protocol_id diff against the previous registries report is
printed and, with --diff-out, written to protocol_id.txt in that directory; the field diff
of the definitions is printed and written to definitions.txt there. The names report is
written after the reports, and its diff is printed and written to names.txt there. After the
names report the update runs cargo run --locked -p mcrs_minecraft_keys_generator, which writes
the sources of the registry keys, and stops if that command fails. Each diff
is computed before the files it describes are replaced. Two runs against one working tree at
the same time are not supported.

recapture runs the oracle task of one fixture into a temporary directory, copies the files
it wrote to their fixture directories and records the version id of assets/minecraft/version.json in
tools/captures.json. With --all it recaptures every fixture one after another, goes on after
a failure and exits non-zero if any fixture failed. It never updates the corpus.

names writes assets/mcrs/reports/names.json from the client jar the descriptor names: the
entry names of every registry of datapack.json that has elements and the tag names of every
registry, in sorted order. It prints the entries and tags added and removed against the stored
file, then runs the key generator. It touches nothing else.

creative-tabs runs the oracle task dumpCreativeTabs, checks its output with the creative report
reader and writes assets/mcrs/reports/creative_tabs.json. The update writes it after the names
report.

block-entities writes the geometry files and the data files of the static block entities under
assets/mcrs from the oracle artefacts and the shape table; --check fails when they differ.

entity-sizes writes the width, height and eye height table of every entity type into
crates/data/entity/mcrs_minecraft_entity_kind/src/entity_size_table.rs from the fixture entity_types.
Run it after recapture entity_types.

bedrock checks out the tag of Mojang/bedrock-samples and writes
crates/data/registry/mcrs_minecraft_client_jar/src/bedrock_objects.json: the path, SHA-1 and size of
each file of the frog, the pig, the player and the warden, and of the slim player geometry and
texture.";

const VERSION_FILE: &str = "assets/minecraft/version.json";
const DESCRIPTOR: &str = "crates/data/registry/mcrs_minecraft_client_jar/src/release.json";
const FONT_HINT: &str = "crates/data/registry/mcrs_minecraft_client_jar/src/font_hint.json";
const INDEX_OBJECTS: &str = "crates/data/registry/mcrs_minecraft_client_jar/src/index_objects.json";
const REPORTS: &str = "assets/mcrs/reports";
const REPORT_FILES: [&str; 3] = ["registries.json", "packets.json", "datapack.json"];
const NAMES_FILE: &str = "names.json";
const DEFINITIONS: [&str; 3] = ["block_definition", "item_definition", "registry_definition"];
const DEFINITIONS_ROOT: &str = "assets/mcrs";

struct Options {
    id: String,
    allow_dirty: bool,
    diff_out: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
enum Recapture {
    All,
    One(String),
}

enum Invocation {
    Recapture(Recapture),
    Names,
    CreativeTabs,
    BlockEntities { check: bool },
    EntitySizes,
    Bedrock(String),
    Reports { id: String, out: PathBuf },
    Translation(Vec<String>),
    Update(Options),
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match command(args).unwrap_or_else(|| usage()) {
        Invocation::Recapture(args) => recapture(&args),
        Invocation::Names => names_report(),
        Invocation::CreativeTabs => workspace().and_then(|root| write_creative_tabs(&root)),
        Invocation::BlockEntities { check: false } => {
            workspace().and_then(|root| block_entity_assets::write(&root))
        }
        Invocation::BlockEntities { check: true } => {
            workspace().and_then(|root| block_entity_assets::check(&root))
        }
        Invocation::EntitySizes => workspace().and_then(|root| entity_sizes::write(&root)),
        Invocation::Bedrock(tag) => workspace().and_then(|root| bedrock::write(&root, &tag)),
        Invocation::Reports { id, out } => reports(&id, &out),
        Invocation::Translation(ids) => translation_tables(&ids),
        Invocation::Update(options) => run(&options),
    };
    if let Err(error) = result {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn workspace() -> Result<PathBuf, UpdateError> {
    workspace_root().ok_or_else(|| {
        UpdateError::Invalid("the working directory lies outside the workspace".to_owned())
    })
}

fn command(args: Vec<String>) -> Option<Invocation> {
    match args.first().map(String::as_str) {
        Some("recapture") => recapture_target(&args[1..]).map(Invocation::Recapture),
        Some("names") => (args.len() == 1).then_some(Invocation::Names),
        Some("creative-tabs") => (args.len() == 1).then_some(Invocation::CreativeTabs),
        Some("block-entities") => match &args[1..] {
            [] => Some(Invocation::BlockEntities { check: false }),
            [flag] if flag == "--check" => Some(Invocation::BlockEntities { check: true }),
            _ => None,
        },
        Some("entity-sizes") => (args.len() == 1).then_some(Invocation::EntitySizes),
        Some("bedrock") => match &args[1..] {
            [tag] if !tag.starts_with('-') => Some(Invocation::Bedrock(tag.clone())),
            _ => None,
        },
        Some("reports") => match &args[1..] {
            [id, flag, out] if flag == "--out" && !id.starts_with('-') => {
                Some(Invocation::Reports {
                    id: id.clone(),
                    out: PathBuf::from(out),
                })
            }
            _ => None,
        },
        Some("translation") => (args.len() > 1 && args[1..].iter().all(|id| !id.starts_with('-')))
            .then(|| Invocation::Translation(args[1..].to_vec())),
        _ => parse(args.into_iter()).map(Invocation::Update),
    }
}

fn recapture_target(args: &[String]) -> Option<Recapture> {
    match args {
        [all] if all == "--all" => Some(Recapture::All),
        [name] if !name.starts_with('-') => Some(Recapture::One(name.clone())),
        _ => None,
    }
}

fn recapture(target: &Recapture) -> Result<(), UpdateError> {
    recapture_in(&workspace()?, target)
}

fn recapture_in(root: &Path, target: &Recapture) -> Result<(), UpdateError> {
    match target {
        Recapture::All => {
            let failed: Vec<&str> = mcrs_minecraft_fixtures::table()
                .iter()
                .filter(|fixture| !recapture_one(root, fixture))
                .map(|fixture| fixture.name.as_str())
                .collect();
            if failed.is_empty() {
                Ok(())
            } else {
                Err(UpdateError::RecaptureFailed(
                    failed.into_iter().map(str::to_owned).collect(),
                ))
            }
        }
        Recapture::One(name) => {
            let fixture = mcrs_minecraft_fixtures::entry(name)?;
            if recapture_one(root, fixture) {
                Ok(())
            } else {
                Err(UpdateError::RecaptureFailed(vec![name.clone()]))
            }
        }
    }
}

fn reports(id: &str, out: &Path) -> Result<(), UpdateError> {
    let jar = generator::fetch(&workspace()?, id)?;
    jar.generate_reports(out)?;
    println!(
        "{id}: protocol {}, jar SHA-1 {}, reports in {}",
        jar.version.protocol_version,
        jar.sha1,
        out.display()
    );
    Ok(())
}

fn translation_tables(ids: &[String]) -> Result<(), UpdateError> {
    let root = workspace()?;
    let mut jars: Vec<(String, generator::ServerJar)> = Vec::new();
    for id in ids {
        let jar = generator::fetch(&root, id)?;
        let protocol = jar.version.protocol_version;
        if let Some((first, _)) = jars
            .iter()
            .find(|(_, held)| held.version.protocol_version == protocol)
        {
            return Err(UpdateError::DuplicateProtocol {
                protocol,
                first: first.clone(),
                second: id.clone(),
            });
        }
        jars.push((id.clone(), jar));
    }
    let lowest = jars
        .iter()
        .map(|(_, jar)| jar.version.protocol_version)
        .min()
        .unwrap_or_default();
    let releases = generator::releases(&root, lowest)?;
    let mut generated: Vec<(i32, String, Vec<translation::Table>)> = Vec::new();
    for (id, jar) in &jars {
        let protocol = jar.version.protocol_version;
        let names = releases.get(&protocol).map_or(&[][..], Vec::as_slice);
        let tables = fixtures::with_scratch("translation", |out| {
            jar.generate_reports(out)?;
            translation::tables(jar, names, &out.join("reports"))
        })?;
        generated.push((protocol, id.clone(), tables));
    }
    for (protocol, id, tables) in &generated {
        translation::write(&root, *protocol, tables)?;
        println!("wrote assets/mcrs/protocol_translation/{protocol} from {id}");
    }
    Ok(())
}

fn names_report() -> Result<(), UpdateError> {
    let root = workspace()?;
    let descriptor = &RELEASE;
    let download = release::Download {
        url: descriptor.jar.url.to_owned(),
        sha1: descriptor.jar.sha1.to_owned(),
        size: descriptor.jar.size,
    };
    let jar = release::jar(&launcher_dir()?, descriptor.id, &download, get)?;
    write_names(&root, &jar, None)
}

fn recapture_one(root: &Path, fixture: &mcrs_minecraft_fixtures::Entry) -> bool {
    match fixtures::recapture(root, fixture) {
        Ok(copied) => {
            let paths: Vec<String> = copied
                .iter()
                .map(|path| {
                    path.strip_prefix(root)
                        .unwrap_or(path)
                        .display()
                        .to_string()
                })
                .collect();
            println!("recapture {}: recaptured {}", fixture.name, paths.join(" "));
            true
        }
        Err(error) => {
            println!("recapture {}: failed {error}", fixture.name);
            false
        }
    }
}

fn parse(args: impl Iterator<Item = String>) -> Option<Options> {
    let mut args = args;
    let (mut id, mut allow_dirty, mut diff_out) = (None, false, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--allow-dirty" => allow_dirty = true,
            "--diff-out" if diff_out.is_none() => diff_out = Some(PathBuf::from(args.next()?)),
            _ if !arg.starts_with('-') && id.is_none() => id = Some(arg),
            _ => return None,
        }
    }
    Some(Options {
        id: id?,
        allow_dirty,
        diff_out,
    })
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn get(url: &str) -> Result<Vec<u8>, UpdateError> {
    Ok(mcrs_minecraft_client_jar::get(url)?)
}

fn run(options: &Options) -> Result<(), UpdateError> {
    let id = options.id.as_str();
    let root = workspace()?;
    release::refuse_dirty(&status(&root)?, options.allow_dirty)?;

    let manifest = get(release::MANIFEST_URL)?;
    let listing = release::resolve(&manifest, id)?;
    let package = get(&listing.url)?;
    release::check(&listing.url, &listing.sha1, None, &package)?;
    let download = release::client(&package)?;
    let jar = release::jar(&launcher_dir()?, &listing.id, &download, get)?;

    let version = corpus::version_from_jar(&jar)?;
    release::check_version(&version, &listing.id)?;
    let descriptor = release::descriptor(&download, &jar, &listing, &package)?;
    let font_hint = release::font_hint(&jar)?;
    let asset_index = release::asset_index(&package)?;
    let index = get(&asset_index.url)?;
    release::check(
        &asset_index.url,
        &asset_index.sha1,
        Some(asset_index.size),
        &index,
    )?;
    let index_objects = release::index_objects(&index)?;

    if corpus::write_if_changed(&root, VERSION_FILE, &version)? {
        println!("wrote {VERSION_FILE}");
    }
    write(&root.join(DESCRIPTOR), &descriptor)?;
    write(&root.join(FONT_HINT), &font_hint)?;
    write(&root.join(INDEX_OBJECTS), &index_objects)?;

    let diff_out = options.diff_out.as_deref();
    with_gradle_output(&root, "dumpReports", "reportsOut", |generated| {
        with_gradle_output(&root, "dumpDefinitions", "definitionsOut", |dumped| {
            blocks::check(
                &generated.join("reports/blocks.json"),
                &dumped.join("block_definition"),
            )?;
            replace_reports(&root, generated, diff_out)?;
            replace_definitions(&root, dumped, diff_out)
        })
    })?;
    write_names(&root, &jar, diff_out)?;
    write_creative_tabs(&root)
}

fn write_creative_tabs(root: &Path) -> Result<(), UpdateError> {
    creative_tabs::write(root, &root.join(REPORTS))
}

fn write_names(root: &Path, jar: &[u8], diff_out: Option<&Path>) -> Result<(), UpdateError> {
    let stored = root.join(REPORTS);
    let new = names::from_jar(jar, &Datapack::read(&stored)?)?;
    let old = Names::read(&stored.join(NAMES_FILE))?;
    let rows = names::diff(&old, &new);
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();

    println!("names diff: {} rows", rows.len());
    print!("{text}");
    write_diff(diff_out, "names.txt", &text)?;
    write(&stored.join(NAMES_FILE), &release::pretty(&new)?)?;

    generate_keys(root)
}

fn generate_keys(root: &Path) -> Result<(), UpdateError> {
    let status = Command::new("cargo")
        .args(["run", "--locked", "-p", "mcrs_minecraft_keys_generator"])
        .current_dir(root)
        .status()
        .map_err(UpdateError::KeysSpawn)?;
    if status.success() {
        Ok(())
    } else {
        Err(UpdateError::KeysFailed(status))
    }
}

fn launcher_dir() -> Result<PathBuf, UpdateError> {
    official_dir().ok_or(UpdateError::NoLauncherDir)
}

fn with_gradle_output(
    root: &Path,
    task: &str,
    property: &str,
    then: impl FnOnce(&Path) -> Result<(), UpdateError>,
) -> Result<(), UpdateError> {
    fixtures::with_scratch(task, |out| {
        fixtures::run_gradle(
            &root.join(fixtures::ORACLE),
            task,
            &[(property, fixtures::utf8(out)?)],
        )?;
        then(out)
    })
}

fn write_diff(diff_out: Option<&Path>, name: &str, text: &str) -> Result<(), UpdateError> {
    let Some(directory) = diff_out else {
        return Ok(());
    };
    fs::create_dir_all(directory).map_err(|error| UpdateError::io(directory, error))?;
    write(&directory.join(name), text)
}

fn replace_reports(
    root: &Path,
    generated: &Path,
    diff_out: Option<&Path>,
) -> Result<(), UpdateError> {
    let stored = root.join(REPORTS);
    let old = registries::read(&stored.join("registries.json"))?;
    let new = registries::read(&generated.join("reports/registries.json"))?;
    let rows = registry_diff::diff(&old, &new);
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();

    println!("protocol_id diff: {} rows", rows.len());
    print!("{text}");
    write_diff(diff_out, "protocol_id.txt", &text)?;

    for name in REPORT_FILES {
        let (from, to) = (generated.join("reports").join(name), stored.join(name));
        fs::copy(&from, &to).map_err(|source| UpdateError::Copy {
            from: from.clone(),
            to: to.clone(),
            source,
        })?;
    }
    Ok(())
}

fn replace_definitions(
    root: &Path,
    dumped: &Path,
    diff_out: Option<&Path>,
) -> Result<(), UpdateError> {
    let stored = root.join(DEFINITIONS_ROOT);
    let mut text = String::new();
    for name in DEFINITIONS {
        text.push_str(&definitions::diff(&stored.join(name), &dumped.join(name))?.summary(name));
    }
    print!("{text}");
    write_diff(diff_out, "definitions.txt", &text)?;
    for name in DEFINITIONS {
        let report = definitions::replace(&stored.join(name), &dumped.join(name))?;
        println!(
            "{name}: {} written, {} deleted",
            report.written.len(),
            report.deleted.len()
        );
    }
    Ok(())
}

fn status(root: &Path) -> Result<String, UpdateError> {
    let definitions = DEFINITIONS.map(|name| format!("{DEFINITIONS_ROOT}/{name}"));
    let mut args = vec!["-C", fixtures::utf8(root)?, "status", "--porcelain", "--"];
    args.extend([VERSION_FILE, REPORTS]);
    args.extend(definitions.iter().map(String::as_str));
    args.extend([DESCRIPTOR, FONT_HINT, INDEX_OBJECTS]);
    String::from_utf8(git(&args)?).map_err(UpdateError::GitOutput)
}

fn git(args: &[&str]) -> Result<Vec<u8>, UpdateError> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(UpdateError::GitSpawn)?;
    if !output.status.success() {
        return Err(UpdateError::GitFailed {
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(output.stdout)
}

fn write(path: &Path, text: &str) -> Result<(), UpdateError> {
    fs::write(path, text).map_err(|error| UpdateError::io(path, error))
}

#[cfg(test)]
mod tests {
    use super::Invocation;
    use super::{Recapture, command, recapture_in, recapture_target};
    use crate::testing::scratch;

    #[test]
    fn a_subcommand_takes_no_stray_arguments() {
        for (args, accepted) in [
            (&["names"][..], true),
            (&["names", "--allow-dirty"], false),
            (&["creative-tabs"], true),
            (&["creative-tabs", "--allow-dirty"], false),
        ] {
            let parsed = command(args.iter().map(std::string::ToString::to_string).collect());
            assert_eq!(
                matches!(parsed, Some(Invocation::Names | Invocation::CreativeTabs)),
                accepted,
                "{args:?}"
            );
            assert!(!matches!(parsed, Some(Invocation::Update(_))), "{args:?}");
        }
    }

    #[test]
    fn a_recapture_names_one_fixture_or_all_and_nothing_else() {
        for (args, expected) in [
            (&["--all"][..], Some(Recapture::All)),
            (&["beard"], Some(Recapture::One("beard".to_owned()))),
            (&["-x"], None),
            (&["--other"], None),
            (&[], None),
            (&["beard", "surface"], None),
            (&["--all", "beard"], None),
        ] {
            let args: Vec<String> = args.iter().map(std::string::ToString::to_string).collect();
            let target = recapture_target(&args);
            assert_eq!(target, expected, "{args:?}");
            let invoked = command(
                ["recapture".to_owned()]
                    .into_iter()
                    .chain(args.clone())
                    .collect(),
            );
            let parsed = match invoked {
                Some(Invocation::Recapture(parsed)) => Some(parsed),
                _ => None,
            };
            assert_eq!(parsed, target, "{args:?}");
        }
    }

    #[cfg(unix)]
    fn oracle_root(script: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let root = scratch("recapture");
        let project = root.join(crate::fixtures::ORACLE);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(root.join("assets/minecraft")).unwrap();
        std::fs::write(
            root.join("assets/minecraft/version.json"),
            mcrs_minecraft_core::VERSION_JSON,
        )
        .unwrap();
        for output in mcrs_minecraft_fixtures::table()
            .iter()
            .flat_map(|fixture| &fixture.outputs)
        {
            std::fs::create_dir_all(root.join(&output.to)).unwrap();
        }
        let gradlew = project.join("gradlew");
        std::fs::write(&gradlew, script).unwrap();
        std::fs::set_permissions(&gradlew, std::fs::Permissions::from_mode(0o755)).unwrap();
        root
    }

    #[cfg(unix)]
    const ONLY_BEARD_SUCCEEDS: &str = r#"#!/bin/sh
echo "$1" >> "$(dirname "$0")/calls.log"
for argument in "$@"; do
    case "$argument" in
        -PoracleOut=*) out="${argument#-PoracleOut=}" ;;
    esac
done
[ "$1" = dumpBeard ] || exit 1
printf MC > "$out/beard.bin"
"#;

    #[cfg(unix)]
    fn calls(root: &std::path::Path) -> Vec<String> {
        std::fs::read_to_string(root.join(crate::fixtures::ORACLE).join("calls.log"))
            .map(|log| log.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    #[cfg(unix)]
    #[test]
    fn recapturing_one_fixture_runs_its_task_stores_its_files_and_records_the_corpus_id() {
        let root = oracle_root(ONLY_BEARD_SUCCEEDS);
        recapture_in(&root, &Recapture::One("beard".to_owned())).unwrap();
        assert_eq!(calls(&root), ["dumpBeard"]);
        assert_eq!(
            std::fs::read(root.join(
                "crates/rules/worldgen/mcrs_minecraft_worldgen/tests/fixtures/vanilla/beard.bin"
            ))
            .unwrap(),
            b"MC"
        );
        let manifest =
            std::fs::read_to_string(root.join(mcrs_minecraft_fixtures::MANIFEST)).unwrap();
        assert_eq!(
            manifest,
            format!(
                "{{\n  \"beard\": \"{}\"\n}}\n",
                mcrs_minecraft_core::VERSION.id
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_task_fails_the_recapture_of_that_fixture() {
        let root = oracle_root(ONLY_BEARD_SUCCEEDS);
        let error = recapture_in(&root, &Recapture::One("surface".to_owned())).unwrap_err();
        assert_eq!(error.to_string(), "recapture failed for surface");
        assert_eq!(calls(&root), ["dumpSurface"]);
        assert!(!root.join(mcrs_minecraft_fixtures::MANIFEST).exists());
    }

    #[cfg(unix)]
    #[test]
    fn an_unknown_fixture_runs_no_task_and_lists_the_known_names() {
        let root = oracle_root(ONLY_BEARD_SUCCEEDS);
        let error = recapture_in(&root, &Recapture::One("no_such_fixture".to_owned())).unwrap_err();
        let names: Vec<&str> = mcrs_minecraft_fixtures::table()
            .iter()
            .map(|fixture| fixture.name.as_str())
            .collect();
        assert_eq!(
            error.to_string(),
            format!(
                "unknown fixture no_such_fixture; known fixtures: {}",
                names.join(", ")
            )
        );
        assert!(calls(&root).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn recapturing_all_goes_on_after_a_failure_and_names_every_fixture_that_failed() {
        let root = oracle_root(ONLY_BEARD_SUCCEEDS);
        let error = recapture_in(&root, &Recapture::All).unwrap_err();
        let table = mcrs_minecraft_fixtures::table();
        let tasks: Vec<&str> = table.iter().map(|fixture| fixture.task.as_str()).collect();
        assert_eq!(calls(&root), tasks);
        let failed: Vec<&str> = table
            .iter()
            .filter(|fixture| fixture.name != "beard")
            .map(|fixture| fixture.name.as_str())
            .collect();
        assert_eq!(
            error.to_string(),
            format!("recapture failed for {}", failed.join(", "))
        );
        assert!(
            root.join(
                "crates/rules/worldgen/mcrs_minecraft_worldgen/tests/fixtures/vanilla/beard.bin"
            )
            .is_file()
        );
    }

    #[cfg(unix)]
    fn every_task_succeeds_script() -> String {
        let mut script = String::from(
            "#!/bin/sh\necho \"$1\" >> \"$(dirname \"$0\")/calls.log\"\nkey=\"$1\"\nfor argument in \"$@\"; do\n    case \"$argument\" in\n        -PoracleOut=*) out=\"${argument#-PoracleOut=}\" ;;\n        -PgoldenOut=*) out=\"${argument#-PgoldenOut=}\" ;;\n        -Pgolden=*) key=\"${argument#-Pgolden=}\" ;;\n    esac\ndone\ncase \"$key\" in\n",
        );
        for fixture in mcrs_minecraft_fixtures::table() {
            let key = if fixture.is_golden() {
                &fixture.name
            } else {
                &fixture.task
            };
            script.push_str(&format!("{key}) "));
            for output in &fixture.outputs {
                let file = match &output.files {
                    mcrs_minecraft_fixtures::Files::Named(name) => name.clone(),
                    mcrs_minecraft_fixtures::Files::Matching(pattern) => pattern.replace('*', "0"),
                };
                script.push_str(&format!("printf x > \"$out/{file}\"; "));
            }
            script.push_str(";;\n");
        }
        script.push_str("*) exit 1 ;;\nesac\n");
        script
    }

    #[cfg(unix)]
    #[test]
    fn recapturing_all_succeeds_when_every_task_does_and_records_every_fixture() {
        let root = oracle_root(&every_task_succeeds_script());
        recapture_in(&root, &Recapture::All).unwrap();
        let table = mcrs_minecraft_fixtures::table();
        assert_eq!(calls(&root).len(), table.len());
        let manifest =
            std::fs::read_to_string(root.join(mcrs_minecraft_fixtures::MANIFEST)).unwrap();
        let recorded: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&manifest).unwrap();
        let names: std::collections::BTreeSet<&str> =
            table.iter().map(|fixture| fixture.name.as_str()).collect();
        assert_eq!(
            recorded
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            names
        );
        assert!(
            recorded
                .values()
                .all(|id| *id == mcrs_minecraft_core::VERSION.id)
        );
    }

    #[test]
    fn the_descriptor_names_the_corpus_version() {
        assert_eq!(
            mcrs_minecraft_client_jar::RELEASE.id,
            mcrs_minecraft_core::VERSION.id
        );
    }
}
