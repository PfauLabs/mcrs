use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use mcrs_minecraft_client_jar::{AssetObject, sha1_hex};
use mcrs_minecraft_pack_file::strict_text;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};

use crate::error::UpdateError;
use crate::{fixtures, release};

const REPOSITORY: &str = "https://github.com/Mojang/bedrock-samples";
const LIST: &str = "crates/data/registry/mcrs_minecraft_client_jar/src/bedrock_objects.json";
const ENTITIES: [&str; 4] = [
    "minecraft:frog",
    "minecraft:pig",
    "minecraft:player",
    "minecraft:warden",
];
const SLIM_GEOMETRY: &str = "geometry.humanoid.customSlim";
const SLIM_TEXTURE: &str = "textures/entity/alex";
const DEFINITION_FOLDERS: [&str; 4] = [
    "animations",
    "animation_controllers",
    "render_controllers",
    "models",
];
const CHECKED_OUT: [&str; 2] = ["entity", "textures"];

#[derive(Deserialize)]
struct EntityFile {
    format_version: String,
    #[serde(rename = "minecraft:client_entity")]
    client_entity: Option<ClientEntity>,
}

#[derive(Deserialize)]
struct ClientEntity {
    description: Description,
}

#[derive(Deserialize)]
struct Description {
    identifier: String,
    min_engine_version: Option<String>,
    #[serde(default)]
    textures: BTreeMap<String, String>,
    #[serde(default)]
    geometry: BTreeMap<String, String>,
    #[serde(default)]
    animations: BTreeMap<String, String>,
    #[serde(default)]
    animation_controllers: Vec<BTreeMap<String, String>>,
    #[serde(default)]
    render_controllers: Vec<RenderController>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RenderController {
    Always(String),
    When(BTreeMap<String, IgnoredAny>),
}

#[derive(Deserialize)]
struct Definitions {
    #[serde(default)]
    animations: BTreeMap<String, IgnoredAny>,
    #[serde(default)]
    animation_controllers: BTreeMap<String, IgnoredAny>,
    #[serde(default)]
    render_controllers: BTreeMap<String, IgnoredAny>,
    #[serde(default, rename = "minecraft:geometry")]
    geometries: Vec<Geometry>,
    #[serde(flatten)]
    rest: BTreeMap<String, IgnoredAny>,
}

#[derive(Deserialize)]
struct Geometry {
    description: GeometryDescription,
}

#[derive(Deserialize)]
struct GeometryDescription {
    identifier: String,
}

struct Definition {
    file: String,
    parent: Option<String>,
}

#[derive(Serialize)]
struct List<'a> {
    tag: &'a str,
    files: Vec<AssetObject<'a>>,
}

pub fn write(root: &Path, tag: &str) -> Result<(), UpdateError> {
    let text = fixtures::with_scratch("bedrock", |out| {
        let samples = out.join("samples");
        check_out(tag, &samples)?;
        list(&samples.join("resource_pack"), tag)
    })?;
    let path = root.join(LIST);
    fs::write(&path, text).map_err(|error| UpdateError::io(&path, error))?;
    println!("wrote {LIST}");
    Ok(())
}

fn check_out(tag: &str, into: &Path) -> Result<(), UpdateError> {
    let into = fixtures::utf8(into)?;
    git(&[
        "clone",
        "--quiet",
        "--depth=1",
        "--filter=blob:none",
        "--sparse",
        "--config=core.autocrlf=false",
        "--branch",
        tag,
        REPOSITORY,
        into,
    ])?;
    let folders: Vec<String> = CHECKED_OUT
        .iter()
        .chain(&DEFINITION_FOLDERS)
        .map(|folder| format!("resource_pack/{folder}"))
        .collect();
    let mut args = vec!["-C", into, "sparse-checkout", "set"];
    args.extend(folders.iter().map(String::as_str));
    git(&args)
}

fn git(args: &[&str]) -> Result<(), UpdateError> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(UpdateError::GitSpawn)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(UpdateError::GitFailed {
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

fn list(pack: &Path, tag: &str) -> Result<String, UpdateError> {
    let index = definitions(pack)?;
    let mut files = BTreeSet::new();
    let mut names = vec![SLIM_GEOMETRY.to_owned()];
    let mut textures = vec![SLIM_TEXTURE.to_owned()];
    for identifier in ENTITIES {
        let (file, entity) = entity(pack, identifier)?;
        files.insert(file);
        textures.extend(entity.textures.into_values());
        names.extend(entity.geometry.into_values());
        names.extend(entity.animations.into_values());
        names.extend(
            entity
                .animation_controllers
                .into_iter()
                .flat_map(BTreeMap::into_values),
        );
        for controller in entity.render_controllers {
            match controller {
                RenderController::Always(name) => names.push(name),
                RenderController::When(when) => names.extend(when.into_keys()),
            }
        }
    }

    let mut seen = BTreeSet::new();
    while let Some(name) = names.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some(defined) = index.get(&name) else {
            println!("not in the pack: {name}");
            continue;
        };
        for definition in defined {
            files.insert(definition.file.clone());
            names.extend(definition.parent.clone());
        }
    }
    for texture in textures {
        let file = format!("{texture}.png");
        if pack.join(&file).is_file() {
            files.insert(file);
        } else {
            println!("not in the pack: {file}");
        }
    }

    let mut held = Vec::new();
    for file in files {
        let path = pack.join(&file);
        let bytes = fs::read(&path).map_err(|error| UpdateError::io(&path, error))?;
        held.push((
            format!("bedrock/{file}"),
            sha1_hex(&bytes),
            bytes.len() as u64,
        ));
    }
    let total: u64 = held.iter().map(|(_, _, size)| size).sum();
    println!("{} files, {total} bytes", held.len());
    release::pretty(&List {
        tag,
        files: held
            .iter()
            .map(|(path, sha1, size)| AssetObject {
                path,
                sha1,
                size: *size,
            })
            .collect(),
    })
}

fn entity(pack: &Path, identifier: &str) -> Result<(String, Description), UpdateError> {
    let mut newest: Option<((Vec<u32>, Vec<u32>), String, Description)> = None;
    for file in json_files(pack, "entity")? {
        let entity: EntityFile = read(pack, &file)?;
        let Some(ClientEntity { description }) = entity.client_entity else {
            continue;
        };
        if description.identifier != identifier {
            continue;
        }
        let age = (
            numbers(
                description
                    .min_engine_version
                    .as_deref()
                    .unwrap_or_default(),
            ),
            numbers(&entity.format_version),
        );
        if newest.as_ref().is_none_or(|(held, ..)| *held < age) {
            newest = Some((age, file, description));
        }
    }
    newest
        .map(|(_, file, description)| (file, description))
        .ok_or_else(|| UpdateError::Invalid(format!("no client entity {identifier}")))
}

fn numbers(version: &str) -> Vec<u32> {
    version
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect()
}

fn definitions(pack: &Path) -> Result<BTreeMap<String, Vec<Definition>>, UpdateError> {
    let mut index: BTreeMap<String, Vec<Definition>> = BTreeMap::new();
    for folder in DEFINITION_FOLDERS {
        for file in json_files(pack, folder)? {
            let held: Definitions = read(pack, &file)?;
            let named = held
                .animations
                .into_keys()
                .chain(held.animation_controllers.into_keys())
                .chain(held.render_controllers.into_keys())
                .chain(
                    held.geometries
                        .into_iter()
                        .map(|geometry| geometry.description.identifier),
                )
                .map(|name| (name, None));
            let legacy = held
                .rest
                .into_keys()
                .filter(|key| key.starts_with("geometry."))
                .map(|key| match key.split_once(':') {
                    Some((name, parent)) => (name.to_owned(), Some(parent.to_owned())),
                    None => (key, None),
                });
            for (name, parent) in named.chain(legacy) {
                index.entry(name).or_default().push(Definition {
                    file: file.clone(),
                    parent,
                });
            }
        }
    }
    Ok(index)
}

fn json_files(pack: &Path, folder: &str) -> Result<Vec<String>, UpdateError> {
    let directory = pack.join(folder);
    let failed = |error| UpdateError::io(&directory, error);
    let mut files = Vec::new();
    for entry in fs::read_dir(&directory).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name();
        let name = format!("{folder}/{}", fixtures::utf8(Path::new(&name))?);
        if entry.file_type().map_err(failed)?.is_dir() {
            files.extend(json_files(pack, &name)?);
        } else if name.ends_with(".json") {
            files.push(name);
        }
    }
    files.sort_unstable();
    Ok(files)
}

fn read<T: DeserializeOwned>(pack: &Path, file: &str) -> Result<T, UpdateError> {
    let path = pack.join(file);
    let text = fs::read_to_string(&path).map_err(|error| UpdateError::io(&path, error))?;
    serde_json::from_str(&strict_text(text.trim_start_matches('\u{feff}')))
        .map_err(|error| UpdateError::json(file, error))
}
