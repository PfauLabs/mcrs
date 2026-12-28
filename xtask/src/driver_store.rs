use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

const BINARY: &str = "mcrs-lint-driver";

pub struct Entry {
    lints: PathBuf,
    path: PathBuf,
}

impl Entry {
    pub fn of(lints: &Path) -> Result<Entry, String> {
        let path = user_cache()?.join("mcrs-lint").join(key(lints)?);
        Ok(Entry {
            lints: lints.to_owned(),
            path: path.join(BINARY),
        })
    }

    pub fn restore(&self, driver: &Path) -> Result<bool, String> {
        let stored = match std::fs::read(&self.path) {
            Ok(stored) => stored,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(format!("could not read {}: {e}", self.path.display())),
        };
        if std::fs::read(driver).is_ok_and(|placed| placed == stored) {
            return Ok(true);
        }
        copy_atomically(&self.path, driver)?;
        println!("took the lint driver from {}", self.path.display());
        Ok(true)
    }

    pub fn publish(&self, driver: &Path) -> Result<(), String> {
        let after = Entry::of(&self.lints)?;
        if after.path != self.path {
            return Err("the inputs of the lint driver changed during the build".to_owned());
        }
        copy_atomically(driver, &self.path)
    }
}

fn copy_atomically(from: &Path, to: &Path) -> Result<(), String> {
    let temporary = to.with_extension(format!("{}.tmp", std::process::id()));
    let copied = to
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::copy(from, &temporary))
        .and_then(|_| std::fs::File::options().write(true).open(&temporary))
        .and_then(|file| file.set_modified(SystemTime::now()))
        .and_then(|()| std::fs::rename(&temporary, to));
    copied.map_err(|e| {
        let _ = std::fs::remove_file(&temporary);
        format!("could not copy {} to {}: {e}", from.display(), to.display())
    })
}

fn user_cache() -> Result<PathBuf, String> {
    if let Some(cache) = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from)
        && cache.is_absolute()
    {
        return Ok(cache);
    }
    let below_home = if cfg!(target_os = "macos") {
        "Library/Caches"
    } else {
        ".cache"
    };
    std::env::home_dir()
        .map(|home| home.join(below_home))
        .ok_or_else(|| "there is no home directory for the user cache".to_owned())
}

fn key(lints: &Path) -> Result<String, String> {
    let mut hasher = DefaultHasher::new();
    let mut inputs = Vec::new();
    for child in children(lints)? {
        if !["target", "fixture"]
            .iter()
            .any(|name| child.ends_with(name))
        {
            collect_files(&child, &mut inputs)?;
        }
    }
    inputs.sort();
    for input in inputs {
        input.strip_prefix(lints).ok().hash(&mut hasher);
        std::fs::read(&input)
            .map_err(|e| format!("could not read {}: {e}", input.display()))?
            .hash(&mut hasher);
    }
    output(lints, "rustc", &["-vV"])?.hash(&mut hasher);
    output(lints, "rustc", &["--print", "sysroot"])?.hash(&mut hasher);
    Ok(format!("{:016x}", hasher.finish()))
}

fn children(directory: &Path) -> Result<Vec<PathBuf>, String> {
    std::fs::read_dir(directory)
        .and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect())
        .map_err(|e: io::Error| format!("could not list {}: {e}", directory.display()))
}

fn collect_files(path: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_dir() {
        for child in children(path)? {
            collect_files(&child, files)?;
        }
    } else if !path.ends_with(".DS_Store") {
        files.push(path.to_owned());
    }
    Ok(())
}

fn output(lints: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let shown = format!("{program} {}", args.join(" "));
    let output = Command::new(program)
        .args(args)
        .current_dir(lints)
        .env_remove("RUSTUP_TOOLCHAIN")
        .output()
        .map_err(|e| format!("could not run {shown}: {e}"))?;
    if !output.status.success() {
        return Err(format!("{shown} failed"));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("{shown} did not print UTF-8: {e}"))
}
