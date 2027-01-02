use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use mcrs_minecraft_captures::{Entry, Files, MANIFEST, Output};
use mcrs_minecraft_core::Version;

use crate::error::UpdateError;
use crate::release;

const VERSION_FILE: &str = "assets/minecraft/version.json";
pub const ORACLE: &str = "tools/vanilla-oracle";

pub type Manifest = BTreeMap<String, String>;

pub fn corpus_id(root: &Path) -> Result<String, UpdateError> {
    let path = root.join(VERSION_FILE);
    let bytes = fs::read(&path).map_err(|error| UpdateError::io(&path, error))?;
    let version: Version<String> = serde_json::from_slice(&bytes)
        .map_err(|error| UpdateError::json(path.display().to_string(), error))?;
    Ok(version.id)
}

pub fn read_manifest(path: &Path) -> Result<Manifest, UpdateError> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| UpdateError::json(path.display().to_string(), error)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::new()),
        Err(error) => Err(UpdateError::io(path, error)),
    }
}

pub fn record(path: &Path, name: &str, id: &str) -> Result<(), UpdateError> {
    let mut manifest = read_manifest(path)?;
    manifest.insert(name.to_owned(), id.to_owned());
    fs::write(path, release::pretty(&manifest)?).map_err(|error| UpdateError::io(path, error))
}

fn read_non_empty(path: &Path) -> Result<Vec<u8>, UpdateError> {
    let bytes = fs::read(path).map_err(|error| UpdateError::io(path, error))?;
    if bytes.is_empty() {
        return Err(UpdateError::EmptyOutput(path.to_path_buf()));
    }
    Ok(bytes)
}

fn collect(
    root: &Path,
    fixture: &Entry,
    out: &Path,
) -> Result<Vec<(PathBuf, Vec<u8>)>, UpdateError> {
    let mut found = Vec::new();
    for output in &fixture.outputs {
        let to = root.join(&output.to);
        match &output.files {
            Files::Named(name) => found.push((to.join(name), read_non_empty(&out.join(name))?)),
            Files::Matching(pattern) => {
                let mut names = Vec::new();
                for entry in fs::read_dir(out).map_err(|error| UpdateError::io(out, error))? {
                    let entry = entry.map_err(|error| UpdateError::io(out, error))?;
                    if entry.path().is_file() {
                        let name = entry.file_name();
                        if !output.files.matches(&name.to_string_lossy()) {
                            return Err(UpdateError::UnmatchedOutput {
                                path: entry.path(),
                                pattern: pattern.to_string(),
                            });
                        }
                        names.push(name);
                    }
                }
                if names.is_empty() {
                    return Err(UpdateError::NoOutput(out.to_path_buf()));
                }
                names.sort();
                for name in names {
                    found.push((to.join(&name), read_non_empty(&out.join(&name))?));
                }
            }
        }
    }
    Ok(found)
}

pub fn store(root: &Path, fixture: &Entry, out: &Path) -> Result<Vec<PathBuf>, UpdateError> {
    let files = collect(root, fixture, out)?;
    let staged = files
        .iter()
        .map(|(to, _)| {
            let mut name = to
                .file_name()
                .ok_or_else(|| {
                    UpdateError::Invalid(format!("{}: a destination has no name", to.display()))
                })?
                .to_owned();
            name.push(".recapture");
            Ok(to.with_file_name(name))
        })
        .collect::<Result<Vec<PathBuf>, UpdateError>>()?;
    for (stage, (_, bytes)) in staged.iter().zip(&files) {
        if let Err(error) = fs::write(stage, bytes) {
            for stage in &staged {
                remove_stage(stage);
            }
            return Err(UpdateError::io(stage, error));
        }
    }
    for (stage, (to, _)) in staged.iter().zip(&files) {
        fs::rename(stage, to).map_err(|error| UpdateError::io(to, error))?;
    }
    Ok(files.into_iter().map(|(to, _)| to).collect())
}

fn remove_stage(stage: &Path) {
    if let Err(error) = fs::remove_file(stage)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("{}: {error}", stage.display());
    }
}

fn remove_scratch(out: &Path) {
    if let Err(error) = fs::remove_dir_all(out)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("{}: {error}", out.display());
    }
}

pub fn with_scratch<T>(
    name: &str,
    then: impl FnOnce(&Path) -> Result<T, UpdateError>,
) -> Result<T, UpdateError> {
    static RUNS: AtomicUsize = AtomicUsize::new(0);
    let out = std::env::temp_dir().join(format!(
        "mcrs-update-{}-{}-{name}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    ));
    remove_scratch(&out);
    let result = fs::create_dir_all(&out)
        .map_err(|error| UpdateError::io(&out, error))
        .and_then(|()| then(&out));
    remove_scratch(&out);
    result
}

pub fn capture(
    root: &Path,
    fixture: &Entry,
    run: impl FnOnce(&Path) -> Result<(), UpdateError>,
) -> Result<Vec<PathBuf>, UpdateError> {
    let id = corpus_id(root)?;
    with_scratch(&fixture.name, |out| {
        run(out)?;
        let copied = store(root, fixture, out)?;
        record(&root.join(MANIFEST), &fixture.name, &id)?;
        Ok(copied)
    })
}

fn current_file(root: &Path, fixture: &Entry) -> Result<PathBuf, UpdateError> {
    match fixture.outputs.first() {
        Some(Output {
            files: Files::Named(file),
            to,
        }) => Ok(root.join(to).join(file)),
        _ => Err(UpdateError::GoldenNotNamed {
            fixture: fixture.name.clone(),
        }),
    }
}

fn properties<'a>(
    root: &Path,
    fixture: &'a Entry,
    out: &'a Path,
) -> Result<Vec<(&'static str, String)>, UpdateError> {
    let out = utf8(out)?.to_owned();
    if !fixture.is_golden() {
        return Ok(vec![("oracleOut", out)]);
    }
    let current = current_file(root, fixture)?;
    Ok(vec![
        ("golden", fixture.name.clone()),
        ("goldenIn", utf8(&current)?.to_owned()),
        ("goldenOut", out),
    ])
}

pub fn recapture(root: &Path, fixture: &Entry) -> Result<Vec<PathBuf>, UpdateError> {
    capture(root, fixture, |out| {
        run_gradle(
            &root.join(ORACLE),
            &fixture.task,
            &properties(root, fixture, out)?,
        )
    })
}

pub fn utf8(path: &Path) -> Result<&str, UpdateError> {
    path.to_str()
        .ok_or_else(|| UpdateError::NotUtf8(path.to_path_buf()))
}

pub fn gradle_arguments(task: &str, properties: &[(&str, impl AsRef<str>)]) -> Vec<String> {
    let mut arguments = vec![
        task.to_owned(),
        "--console=plain".into(),
        "--no-daemon".into(),
    ];
    arguments.extend(
        properties
            .iter()
            .map(|(name, value)| format!("-P{name}={}", value.as_ref())),
    );
    arguments
}

pub fn run_gradle(
    project: &Path,
    task: &str,
    properties: &[(&str, impl AsRef<str>)],
) -> Result<(), UpdateError> {
    let wrapper = if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    };
    let status = Command::new(project.join(wrapper))
        .args(gradle_arguments(task, properties))
        .current_dir(project)
        .status()
        .map_err(|source| UpdateError::GradleSpawn {
            task: task.to_owned(),
            source,
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(UpdateError::GradleFailed {
            task: task.to_owned(),
            status,
        })
    }
}
