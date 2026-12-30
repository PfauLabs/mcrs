#![expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "an application has no caller to return an error to"
)]
#![expect(
    clippy::disallowed_types,
    reason = "the update tool parses the game's JSON reports as they come"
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
mod entity_types;
mod error;
mod fixtures;
mod generator;
mod names;
mod registry_diff;
mod release;
mod translation;

const USAGE: &str = "\
usage: mcrs_minecraft_update <version id> [--allow-dirty] [--diff-out <directory>]
       mcrs_minecraft_update recapture <fixture name | --all>
       mcrs_minecraft_update names
       mcrs_minecraft_update creative-tabs
       mcrs_minecraft_update block-entities [--check]
       mcrs_minecraft_update entity-types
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

entity-types writes the size, the baby size and age scale, the tracking range, the update interval,
the class, the fire immunity, the peaceful rule and the summonable flag of every entity type into
crates/data/entity/mcrs_minecraft_entity_kind/src/entity_type_table.rs from the fixtures entity_types and attributes. Run it after recapture of one of them.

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
    EntityTypes,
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
        Invocation::EntityTypes => workspace().and_then(|root| entity_types::write(&root)),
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
        Some("entity-types") => (args.len() == 1).then_some(Invocation::EntityTypes),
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
    #[test]
    fn the_descriptor_names_the_corpus_version() {
        assert_eq!(
            mcrs_minecraft_client_jar::RELEASE.id,
            mcrs_minecraft_core::VERSION.id
        );
    }
}
