use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::schedule::{Chunk, Plan, Ranges, Stepped, WORKERS};
use crate::{
    Artifact, AssetObject, Directory, Files, INDEX_OBJECTS, IndexLayer, JarError, Progress,
    RELEASE, Release, VanillaDataError, font_files, lock, verify,
};

const CHUNK: u64 = 1 << 20;
const READ: usize = 64 << 10;
pub(crate) const FIRST_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const OBJECT_BODY_TIMEOUT: Duration = Duration::from_secs(60);
const OBJECT_ATTEMPTS: u32 = 4;

pub(crate) fn home() -> Option<PathBuf> {
    std::env::home_dir()
}

#[cfg_attr(
    windows,
    expect(
        clippy::disallowed_methods,
        reason = "the launcher directory is an operating-system location, not configuration"
    )
)]
pub fn official_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return home().map(|home| home.join("Library/Application Support/minecraft"));
    #[cfg(windows)]
    return std::env::var_os("APPDATA").map(|data| PathBuf::from(data).join(".minecraft"));
    #[cfg(not(any(target_os = "macos", windows)))]
    return home().map(|home| home.join(".minecraft"));
}

pub(crate) fn download_dir() -> Result<PathBuf, VanillaDataError> {
    official_dir()
        .map(|dir| dir.join("versions").join(RELEASE.id))
        .ok_or(VanillaDataError::NoLauncherDir)
}

pub fn candidates() -> Vec<PathBuf> {
    let id = RELEASE.id;
    let installed = format!("versions/{id}/{id}.jar");
    let mut paths: Vec<PathBuf> = official_dir()
        .map(|dir| dir.join(&installed))
        .into_iter()
        .collect();
    paths.extend(third_party_launcher_jars(id, &installed));
    paths
}

fn prism_launcher_jar(base: &Path, id: &str) -> PathBuf {
    base.join(format!(
        "PrismLauncher/libraries/com/mojang/minecraft/{id}/minecraft-{id}-client.jar"
    ))
}

#[cfg(target_os = "macos")]
fn prism_launcher_base() -> Option<PathBuf> {
    home().map(|home| home.join("Library/Application Support"))
}

#[cfg(windows)]
#[expect(
    clippy::disallowed_methods,
    reason = "the launcher directory is an operating-system location, not configuration"
)]
fn prism_launcher_base() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn prism_launcher_base() -> Option<PathBuf> {
    home().map(|home| home.join(".local/share"))
}

pub(crate) fn prism_launcher_dir() -> Option<PathBuf> {
    prism_launcher_base().map(|base| base.join("PrismLauncher"))
}

#[cfg(target_os = "macos")]
fn third_party_launcher_jars(id: &str, installed: &str) -> Vec<PathBuf> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let support = home.join("Library/Application Support");
    let mut paths = vec![prism_launcher_jar(&support, id)];
    for settings in ["tlauncher-2.0.properties", "legacy.properties"] {
        let Ok(text) = fs::read_to_string(support.join("tlauncher").join(settings)) else {
            continue;
        };
        paths.extend(
            text.lines()
                .filter_map(|line| line.strip_prefix("minecraft.gamedir="))
                .map(|dir| Path::new(dir.trim()).join(installed)),
        );
    }
    paths
}

#[cfg(not(target_os = "macos"))]
fn third_party_launcher_jars(id: &str, _installed: &str) -> Vec<PathBuf> {
    prism_launcher_base()
        .map(|base| prism_launcher_jar(&base, id))
        .into_iter()
        .collect()
}

pub fn locate(paths: &[PathBuf], artifact: &Artifact, progress: &Progress) -> Option<Vec<u8>> {
    paths.iter().find_map(|path| {
        if fs::metadata(path).ok()?.len() != artifact.size {
            return None;
        }
        progress.total.store(artifact.size, Ordering::Relaxed);
        *lock(&progress.status) = format!("Checking {}", path.display());
        let bytes = read_counting(path, progress).ok()?;
        genuine(path, artifact, bytes)
    })
}

fn checked(path: &Path, artifact: &Artifact) -> Option<Vec<u8>> {
    if fs::metadata(path).ok()?.len() != artifact.size {
        return None;
    }
    genuine(path, artifact, fs::read(path).ok()?)
}

fn genuine(path: &Path, artifact: &Artifact, bytes: Vec<u8>) -> Option<Vec<u8>> {
    if !verify(artifact, &bytes) {
        tracing::warn!(path = %path.display(), expected = artifact.sha1, "skipping a file with the wrong SHA-1");
        return None;
    }
    tracing::info!(path = %path.display(), "using {}", artifact.url);
    Some(bytes)
}

pub(crate) fn read_counting(path: &Path, progress: &Progress) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut bytes = Vec::new();
    progress.done.store(0, Ordering::Relaxed);
    while (&mut file).take(CHUNK).read_to_end(&mut bytes)? > 0 {
        progress.done.store(bytes.len() as u64, Ordering::Relaxed);
    }
    Ok(bytes)
}

pub fn resolve(pick: impl FnMut(&str) -> bool) -> Result<Files, VanillaDataError> {
    let mut download = Download::new(pick);
    while !download.is_finished() {
        if let Some(files) = download.step()?.assets {
            return Ok(files);
        }
    }
    Err(VanillaDataError::NotInstalled { id: RELEASE.id })
}

pub fn index_assets(objects: &str) -> IndexLayer {
    let store = official_dir().map(|dir| dir.join("assets").join("objects"));
    std::thread::scope(|scope| {
        let tasks: Vec<_> = INDEX_OBJECTS
            .iter()
            .map(|object| scope.spawn(|| font_object(object, objects, store.as_deref())))
            .collect();
        IndexLayer::gather(INDEX_OBJECTS.iter().zip(tasks).map(|(object, task)| {
            let bytes = task
                .join()
                .unwrap_or_else(|_| Err("the fetch panicked".to_owned()));
            (object, bytes)
        }))
    })
}

fn font_object(
    object: &AssetObject,
    objects: &str,
    store: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let kept = store.map(|store| store.join(object.directory()).join(object.sha1));
    if let Some(bytes) = kept
        .as_ref()
        .and_then(|path| fs::read(path).ok())
        .filter(|bytes| object.holds(bytes))
    {
        return Ok(bytes);
    }
    let bytes = fetch_object(object, objects)?;
    if let Some(path) = &kept
        && let Err(error) = keep_object(path, &bytes)
    {
        tracing::warn!(path = %path.display(), "cannot keep a font object: {error}");
    }
    Ok(bytes)
}

fn fetch_object(object: &AssetObject, objects: &str) -> Result<Vec<u8>, String> {
    let url = object.url(objects);
    let agent = agent_with(OBJECT_BODY_TIMEOUT);
    let mut backoff = FIRST_BACKOFF;
    let mut failure = String::new();
    for attempt in 0..OBJECT_ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(backoff);
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
        let body = agent
            .get(&url)
            .call()
            .map_err(|error| error.to_string())
            .and_then(|response| {
                response
                    .into_body()
                    .with_config()
                    .limit(u64::MAX)
                    .read_to_vec()
                    .map_err(|error| error.to_string())
            });
        match body {
            Ok(bytes) if object.holds(&bytes) => return Ok(bytes),
            Ok(_) => failure = "it is not the pinned object".to_owned(),
            Err(error) => failure = error,
        }
        tracing::debug!(%url, attempt, "a font object failed: {failure}");
    }
    Err(format!("{url}: {failure}"))
}

fn keep_object(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    mcrs_atomic_file::write_atomic(path, bytes)
}

fn local(jar: &[u8], pick: impl FnMut(&str) -> bool) -> Result<Stepped, VanillaDataError> {
    let directory = Directory::of(jar).map_err(VanillaDataError::MalformedJar)?;
    let fonts = font_files(&directory, &[(0, jar)]).map_err(VanillaDataError::MalformedJar)?;
    let assets = directory
        .unpack(&[(0, jar)], pick)
        .map_err(VanillaDataError::MalformedJar)?;
    let size = jar.len() as u64;
    Ok(Stepped {
        done: size,
        total: size,
        total_known: true,
        status: "Unpacking the client jar".to_owned(),
        fonts: Some(fonts),
        assets: Some(assets),
    })
}

pub struct Download<P> {
    release: &'static Release<'static>,
    pick: P,
    workers: usize,
    backoff: Backoff,
    state: State,
}

enum State {
    Locate(Vec<PathBuf>),
    Open(PathBuf),
    Fetch(Box<Fetching>),
    Settle(Box<Fetching>),
    Record(PathBuf),
    Finished,
}

struct Fetching {
    file: File,
    jar: PathBuf,
    part: PathBuf,
    sidecar: PathBuf,
    plan: Plan,
    agent: ureq::Agent,
    failure: Option<String>,
}

impl<P: FnMut(&str) -> bool> Download<P> {
    pub fn new(pick: P) -> Self {
        let mut candidates = candidates();
        candidates.reverse();
        Self {
            release: &RELEASE,
            pick,
            workers: WORKERS,
            backoff: Backoff::new(FIRST_BACKOFF),
            state: State::Locate(candidates),
        }
    }

    pub(crate) fn into_dir(
        release: &'static Release<'static>,
        dir: PathBuf,
        workers: usize,
        first_backoff: Duration,
        pick: P,
    ) -> Self {
        Self {
            release,
            pick,
            workers,
            backoff: Backoff::new(first_backoff),
            state: State::Open(dir),
        }
    }

    pub fn is_finished(&self) -> bool {
        matches!(self.state, State::Finished)
    }

    pub fn step(&mut self) -> Result<Stepped, VanillaDataError> {
        let release = self.release;
        let (state, stepped) = match std::mem::replace(&mut self.state, State::Finished) {
            State::Locate(mut candidates) => match candidates.pop() {
                Some(path) => {
                    let status = format!("Checking {}", path.display());
                    match checked(&path, &release.jar) {
                        Some(jar) => (State::Finished, local(&jar, &mut self.pick)?),
                        None => (State::Locate(candidates), status_only(status)),
                    }
                }
                None => (State::Open(download_dir()?), Stepped::default()),
            },
            State::Open(dir) => self.open(dir)?,
            State::Fetch(fetching) => self.fetch(fetching),
            State::Settle(fetching) => self.settle(fetching),
            State::Record(path) => self.record(path),
            State::Finished => (State::Finished, Stepped::default()),
        };
        self.state = state;
        Ok(stepped)
    }

    fn open(&mut self, dir: PathBuf) -> Result<(State, Stepped), VanillaDataError> {
        self.backoff.wait();
        let release = self.release;
        let jar = dir.join(format!("{}.jar", release.id));
        let part = with_suffix(&jar, ".part");
        let sidecar = with_suffix(&part, ".ranges");
        match open(release, &jar, &part, &sidecar) {
            Ok(Opened::Installed(bytes)) => Ok((State::Finished, local(&bytes, &mut self.pick)?)),
            Ok(Opened::Part(file, held)) => {
                self.backoff.reset();
                tracing::info!(part = %part.display(), ranges = ?held, "downloading {}", release.jar.url);
                let fetching = Fetching {
                    file,
                    jar,
                    part,
                    sidecar,
                    plan: Plan::new(release, held),
                    agent: agent(),
                    failure: None,
                };
                let stepped = fetching.plan.progress();
                Ok((State::Fetch(Box::new(fetching)), stepped))
            }
            Err(error) => Ok((State::Open(dir), status_only(self.backoff.failed(&error)))),
        }
    }

    fn fetch(&mut self, mut fetching: Box<Fetching>) -> (State, Stepped) {
        self.backoff.wait();
        let jar = 0..self.release.jar.size;
        let whole = std::slice::from_ref(&jar);
        let chunks = fetching.plan.claim(self.workers);
        if !chunks.is_empty() {
            let reached = round(
                &fetching.file,
                &fetching.agent,
                self.release.jar.url,
                &chunks,
            );
            let mut failure = None;
            for (chunk, (reached, result)) in chunks.iter().zip(reached) {
                if reached > chunk.range.start {
                    self.backoff.reset();
                }
                fetching.plan.settle(chunk, reached);
                if let Err(error) = result {
                    failure = Some(error);
                }
            }
            fetching.failure = failure.map(|error| {
                let status = self.backoff.failed(&error);
                tracing::warn!("{status}");
                status
            });
            save_ranges(&fetching.sidecar, fetching.plan.record());
        }
        let mut stepped = Stepped::default();
        let file = &fetching.file;
        fetching
            .plan
            .advance(|span| read_span(file, span), &mut self.pick, &mut stepped);
        if stepped.assets.is_some() {
            fetching.plan.fetch_rest(whole);
        }
        let Stepped {
            done,
            total,
            total_known,
            status,
            ..
        } = fetching.plan.progress();
        (
            stepped.done,
            stepped.total,
            stepped.total_known,
            stepped.status,
        ) = (done, total, total_known, status);
        if let Some(failure) = &fetching.failure {
            stepped.status.clone_from(failure);
        }
        if stepped.assets.is_none() && fetching.plan.is_delivered() && fetching.plan.holds(whole) {
            match read_span(&fetching.file, jar.clone()) {
                Ok(bytes) if verify(&self.release.jar, &bytes) => {
                    return (State::Settle(fetching), stepped);
                }
                _ => {
                    tracing::warn!("the downloaded jar fails its SHA-1; fetching it again");
                    fetching.plan.fetch_again(whole);
                }
            }
        }
        (State::Fetch(fetching), stepped)
    }

    fn settle(&mut self, fetching: Box<Fetching>) -> (State, Stepped) {
        self.backoff.wait();
        match fs::rename(&fetching.part, &fetching.jar) {
            Ok(()) => {
                self.backoff.reset();
                remove_leftover(&fetching.sidecar);
                tracing::info!(path = %fetching.jar.display(), "downloaded the client jar");
                let json = fetching
                    .jar
                    .with_file_name(format!("{}.json", self.release.id));
                (
                    State::Record(json),
                    self.complete("Recording the client jar"),
                )
            }
            Err(error) => {
                let error = format!("cannot move {} into place: {error}", fetching.jar.display());
                let status = self.backoff.failed(&error);
                (State::Settle(fetching), self.complete(&status))
            }
        }
    }

    fn record(&mut self, path: PathBuf) -> (State, Stepped) {
        self.backoff.wait();
        let json = &self.release.json;
        if checked(&path, json).is_some() {
            return (State::Finished, self.complete("Downloaded the client jar"));
        }
        let written = get(json.url)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                if verify(json, &bytes) {
                    Ok(bytes)
                } else {
                    Err(format!("{} fails its SHA-1", json.url))
                }
            })
            .and_then(|bytes| {
                mcrs_atomic_file::write_atomic(&path, &bytes)
                    .map_err(|error| format!("cannot write {}: {error}", path.display()))
            });
        match written {
            Ok(()) => (State::Finished, self.complete("Downloaded the client jar")),
            Err(error) => {
                let status = self.backoff.failed(&error);
                (State::Record(path), self.complete(&status))
            }
        }
    }

    fn complete(&self, status: &str) -> Stepped {
        Stepped {
            done: self.release.jar.size,
            total: self.release.jar.size,
            total_known: true,
            status: status.to_owned(),
            fonts: None,
            assets: None,
        }
    }
}

fn status_only(status: String) -> Stepped {
    Stepped {
        status,
        ..Stepped::default()
    }
}

enum Opened {
    Installed(Vec<u8>),
    Part(File, Ranges),
}

fn open(release: &Release, jar: &Path, part: &Path, sidecar: &Path) -> Result<Opened, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", part.display());
    if let Some(dir) = part.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(part)
        .map_err(failed)?;
    file.lock().map_err(failed)?;
    if let Some(bytes) = checked(jar, &release.jar) {
        if file.metadata().is_ok_and(|metadata| metadata.len() == 0) {
            remove_leftover(part);
        }
        return Ok(Opened::Installed(bytes));
    }
    let held = if file.metadata().map_err(failed)?.len() == release.jar.size {
        load_ranges(sidecar, release.jar.size)
    } else {
        file.set_len(release.jar.size).map_err(failed)?;
        Ranges::default()
    };
    Ok(Opened::Part(file, held))
}

fn read_span(file: &File, span: Range<u64>) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0; (span.end - span.start) as usize];
    read_at(file, &mut bytes, span.start).map_err(|error| error.to_string())?;
    Ok(bytes)
}

fn round(
    file: &File,
    agent: &ureq::Agent,
    url: &str,
    chunks: &[Chunk],
) -> Vec<(u64, Result<(), String>)> {
    std::thread::scope(|scope| {
        let fetches: Vec<_> = chunks
            .iter()
            .enumerate()
            .map(|(id, chunk)| {
                std::thread::Builder::new()
                    .name(format!("client jar {id}"))
                    .spawn_scoped(scope, move || {
                        tracing::debug!(
                            worker = id,
                            group = chunk.group,
                            start = chunk.range.start,
                            end = chunk.range.end,
                            "fetching"
                        );
                        let mut reached = chunk.range.start;
                        let result = fetch_range(file, agent, url, &chunk.range, &mut reached);
                        (reached, result)
                    })
            })
            .collect();
        fetches
            .into_iter()
            .zip(chunks)
            .map(|(fetch, chunk)| match fetch {
                Ok(fetch) => {
                    let Ok(done) = fetch.join() else {
                        let (start, end) = (chunk.range.start, chunk.range.end);
                        tracing::error!(start, end, "a download thread panicked");
                        return (
                            start,
                            Err(format!("the fetch of bytes {start}..{end} panicked")),
                        );
                    };
                    done
                }
                Err(error) => (
                    chunk.range.start,
                    Err(format!("a download thread did not start: {error}")),
                ),
            })
            .collect()
    })
}

fn fetch_range(
    file: &File,
    agent: &ureq::Agent,
    url: &str,
    range: &Range<u64>,
    reached: &mut u64,
) -> Result<(), String> {
    let response = agent
        .get(url)
        .header("Range", format!("bytes={}-{}", range.start, range.end - 1))
        .call()
        .map_err(|error| error.to_string())?;
    let mut position = match response.status().as_u16() {
        206 => response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value
                    .strip_prefix("bytes ")?
                    .split('-')
                    .next()?
                    .parse()
                    .ok()
            })
            .ok_or("a partial response without a readable Content-Range")?,
        _ => 0,
    };
    if position > range.start {
        return Err(format!(
            "asked for byte {} and got byte {position}",
            range.start
        ));
    }
    let mut body = response.into_body().into_reader();
    let mut buffer = vec![0; READ];
    while *reached < range.end {
        let read = body.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            return Err(format!("the connection closed at byte {reached}"));
        }
        let from = (*reached).max(position);
        let to = (position + read as u64).min(range.end);
        if from < to {
            let bytes = buffer
                .get((from - position) as usize..(to - position) as usize)
                .ok_or("a read overran its buffer")?;
            write_at(file, bytes, from).map_err(|error| error.to_string())?;
            *reached = to;
        }
        position += read as u64;
    }
    Ok(())
}

fn agent() -> ureq::Agent {
    agent_with(Duration::from_secs(30))
}

fn agent_with(body: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(body))
        .build()
        .into()
}

pub fn get(url: &str) -> Result<Vec<u8>, JarError> {
    agent()
        .get(url)
        .call()
        .map_err(|error| JarError::Http(Box::new(error)))?
        .into_body()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()
        .map_err(|error| JarError::Http(Box::new(error)))
}

struct Backoff {
    first: Duration,
    next: Duration,
    due: bool,
}

impl Backoff {
    fn new(first: Duration) -> Self {
        Self {
            first,
            next: first,
            due: false,
        }
    }

    fn failed(&mut self, error: &str) -> String {
        self.due = true;
        format!("{error}; retrying in {:?}", self.next)
    }

    fn wait(&mut self) {
        if self.due {
            std::thread::sleep(self.next);
            self.next = (self.next * 2).min(MAX_BACKOFF);
            self.due = false;
        }
    }

    fn reset(&mut self) {
        self.next = self.first;
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn load_ranges(path: &Path, size: u64) -> Ranges {
    let mut ranges = Ranges::default();
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() != ErrorKind::NotFound {
                tracing::warn!(path = %path.display(), %error, "cannot read the recorded download");
            }
            return ranges;
        }
    };
    for line in text.lines() {
        if let Some((start, end)) = line.split_once(' ')
            && let (Ok(start), Ok(end)) = (start.parse::<u64>(), end.parse::<u64>())
        {
            ranges.insert(start..end.min(size));
        }
    }
    ranges
}

fn remove_leftover(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != ErrorKind::NotFound
    {
        tracing::warn!(path = %path.display(), %error, "cannot remove the leftover file");
    }
}

fn save_ranges(path: &Path, text: String) {
    let temporary = with_suffix(path, ".tmp");
    if let Err(error) = fs::write(&temporary, text).and_then(|()| fs::rename(&temporary, path)) {
        tracing::warn!("cannot record the download in {}: {error}", path.display());
    }
}

#[cfg(unix)]
fn write_at(file: &File, bytes: &[u8], at: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, bytes, at)
}

#[cfg(unix)]
fn read_at(file: &File, bytes: &mut [u8], at: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, bytes, at)
}

#[cfg(windows)]
fn write_at(file: &File, mut bytes: &[u8], mut at: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !bytes.is_empty() {
        let written = file.seek_write(bytes, at)?;
        bytes = &bytes[written..];
        at += written as u64;
    }
    Ok(())
}

#[cfg(windows)]
fn read_at(file: &File, mut bytes: &mut [u8], mut at: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !bytes.is_empty() {
        let read = file.seek_read(bytes, at)?;
        if read == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        bytes = &mut bytes[read..];
        at += read as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use crate::fonts::{FontHint, is_texture};
    use crate::schedule::{ASSETS, DIRECTORY, FONTS, HINTED_FONTS, REST, TEXTURES};
    use crate::tests::{entries, sample_jar};
    use crate::{directory_digest, sha1_hex};

    use super::*;

    const TEST_BACKOFF: Duration = Duration::from_millis(10);

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mcrs_client_jar-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[derive(Clone, Copy, Default)]
    struct Behaviour {
        ignore_range: bool,
        cut_after: Option<usize>,
        delay: Duration,
    }

    struct Server {
        url: String,
        requests: Arc<Mutex<Vec<Range<u64>>>>,
        peak: Arc<AtomicUsize>,
    }

    fn serve(jar: &[u8], json: &[u8], behaviour: Behaviour) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server {
            url: format!("http://{}", listener.local_addr().unwrap()),
            requests: Arc::default(),
            peak: Arc::default(),
        };
        let (requests, peak) = (server.requests.clone(), server.peak.clone());
        let (jar, json) = (Arc::new(jar.to_vec()), Arc::new(json.to_vec()));
        let live = Arc::new(AtomicUsize::new(0));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (jar, json, requests, peak, live) = (
                    jar.clone(),
                    json.clone(),
                    requests.clone(),
                    peak.clone(),
                    live.clone(),
                );
                std::thread::spawn(move || {
                    peak.fetch_max(live.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    respond(stream.unwrap(), &jar, &json, behaviour, &requests);
                    live.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        server
    }

    fn respond(
        mut stream: TcpStream,
        jar: &[u8],
        json: &[u8],
        behaviour: Behaviour,
        requests: &Mutex<Vec<Range<u64>>>,
    ) {
        let mut head = Vec::new();
        let mut byte = [0];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                return;
            }
            head.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
        let wants_json = head
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .ends_with(".json");
        let body = if wants_json { json } else { jar };
        let range = head
            .lines()
            .find_map(|line| line.strip_prefix("range: bytes="))
            .and_then(|range| {
                let (start, end) = range.trim().split_once('-')?;
                Some(start.parse::<u64>().ok()?..end.parse::<u64>().ok()? + 1)
            });
        if !wants_json && let Some(range) = &range {
            requests.lock().unwrap().push(range.clone());
        }
        std::thread::sleep(behaviour.delay);
        let (status, start, end) = match range {
            Some(range) if !behaviour.ignore_range => (
                "206 Partial Content",
                range.start as usize,
                (range.end as usize).min(body.len()),
            ),
            _ => ("200 OK", 0, body.len()),
        };
        let header = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{}\r\nConnection: close\r\n\r\n",
            end - start,
            end - 1,
            body.len()
        );
        let sent = behaviour
            .cut_after
            .map_or(end, |cut| (start + cut).min(end));
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(&body[start..sent]);
    }

    const JSON: &[u8] = br#"{"id":"sample"}"#;

    fn leak(text: String) -> &'static str {
        Box::leak(text.into_boxed_str())
    }

    fn release(jar: &[u8], url: &str, hint: String) -> &'static Release<'static> {
        let (directory_sha1, directory_size) = directory_digest(jar).unwrap();
        let jar_url = leak(format!("{url}/client.jar"));
        Box::leak(Box::new(Release {
            id: "sample",
            jar: Artifact {
                url: jar_url,
                sha1: leak(sha1_hex(jar)),
                size: jar.len() as u64,
            },
            directory: Artifact {
                url: jar_url,
                sha1: leak(directory_sha1),
                size: directory_size,
            },
            json: Artifact {
                url: leak(format!("{url}/sample.json")),
                sha1: leak(sha1_hex(JSON)),
                size: JSON.len() as u64,
            },
            font_hint: leak(hint),
        }))
    }

    fn hint(jar: &[u8]) -> FontHint {
        FontHint::of(jar, &sha1_hex(jar)).unwrap()
    }

    fn hint_text(hint: &FontHint) -> String {
        serde_json::to_string(hint).unwrap()
    }

    fn font_names(files: &Files) -> Vec<&str> {
        let mut names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        names
    }

    fn assert_complete(dir: &Path, release: &Release) {
        let id = release.id;
        assert!(verify(
            &release.jar,
            &fs::read(dir.join(format!("{id}.jar"))).unwrap()
        ));
        assert!(verify(
            &release.json,
            &fs::read(dir.join(format!("{id}.json"))).unwrap()
        ));
        assert!(!dir.join(format!("{id}.jar.part")).exists());
        assert!(!dir.join(format!("{id}.jar.part.ranges")).exists());
    }

    fn group_of(jar: &[u8], range: &Range<u64>) -> u32 {
        let directory = Directory::of(jar).unwrap();
        let within = |spans: Vec<Range<u64>>| spans.iter().any(|span| span.contains(&range.start));
        if within(hint(jar).spans()) {
            HINTED_FONTS
        } else if range.start >= directory.start() {
            DIRECTORY
        } else if within(directory.spans(is_texture)) {
            TEXTURES
        } else if within(directory.spans(|_| true)) {
            ASSETS
        } else {
            REST
        }
    }

    #[derive(Default)]
    struct Run {
        files: Files,
        fonts: Vec<Files>,
        statuses: Vec<String>,
    }

    fn until_assets(download: &mut Download<impl FnMut(&str) -> bool>) -> Run {
        let mut run = Run::default();
        loop {
            let stepped = download.step().unwrap();
            run.statuses.push(stepped.status);
            run.fonts.extend(stepped.fonts);
            if let Some(files) = stepped.assets {
                run.files = files;
                return run;
            }
        }
    }

    fn finish(download: &mut Download<impl FnMut(&str) -> bool>) {
        while !download.is_finished() {
            download.step().unwrap();
        }
    }

    fn into_dir(
        release: &'static Release<'static>,
        dir: &Path,
        workers: usize,
    ) -> Download<impl FnMut(&str) -> bool> {
        Download::into_dir(release, dir.to_owned(), workers, TEST_BACKOFF, |_| true)
    }

    #[test]
    fn a_candidate_of_the_wrong_size_is_not_read() {
        let dir = scratch("wrong-size");
        let jar = dir.join("client.jar");
        fs::write(&jar, b"too short").unwrap();
        let sha1 = sha1_hex(b"client jar");
        let artifact = Artifact {
            url: "",
            sha1: &sha1,
            size: 10,
        };
        let progress = Progress::default();

        assert_eq!(locate(&[jar], &artifact, &progress), None);
        assert_eq!(*lock(&progress.status), "");
        assert_eq!(progress.total.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_candidate_with_the_wrong_digest_is_skipped_for_the_next() {
        let dir = scratch("wrong-digest");
        let patched = dir.join("patched.jar");
        let genuine = dir.join("genuine.jar");
        fs::write(&patched, b"client jaR").unwrap();
        fs::write(&genuine, b"client jar").unwrap();
        let sha1 = sha1_hex(b"client jar");
        let artifact = Artifact {
            url: "",
            sha1: &sha1,
            size: 10,
        };
        let progress = Progress::default();

        let found = locate(
            &[dir.join("missing.jar"), patched, genuine],
            &artifact,
            &progress,
        );

        assert_eq!(found.as_deref(), Some(&b"client jar"[..]));
        assert_eq!(progress.done.load(Ordering::Relaxed), 10);
    }

    #[test]
    fn fonts_come_first_through_cut_connections_and_the_jar_completes_behind() {
        let jar = sample_jar();
        let server = serve(
            &jar,
            JSON,
            Behaviour {
                cut_after: Some(20_000),
                ..Behaviour::default()
            },
        );
        let release = release(&jar, &server.url, hint_text(&hint(&jar)));
        let dir = scratch("in-order");
        let mut download = into_dir(release, &dir, 1);

        let Run {
            files,
            fonts: delivered,
            statuses: seen,
        } = until_assets(&mut download);
        finish(&mut download);

        assert_eq!(files, entries(&jar, |_| true));
        assert_eq!(delivered.len(), 1);
        assert_eq!(
            font_names(&delivered[0]),
            [
                "minecraft/font/default.json",
                "minecraft/font/include/default.json",
                "minecraft/textures/font/ascii.png"
            ]
        );
        assert_complete(&dir, release);
        let groups: Vec<u32> = server
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|range| group_of(&jar, range))
            .collect();
        assert_eq!(groups[0], HINTED_FONTS, "{groups:?}");
        assert!(groups.is_sorted(), "{groups:?}");
        assert!(
            groups.contains(&TEXTURES) && groups.contains(&REST),
            "{groups:?}"
        );
        assert!(
            seen.iter().any(|status| status.contains("retrying in")),
            "{seen:?}"
        );
    }

    #[test]
    fn several_workers_fetch_at_once() {
        let jar = sample_jar();
        let server = serve(
            &jar,
            JSON,
            Behaviour {
                delay: Duration::from_millis(100),
                ..Behaviour::default()
            },
        );
        let release = release(&jar, &server.url, hint_text(&hint(&jar)));
        let dir = scratch("parallel");

        let mut download = into_dir(release, &dir, 4);
        let files = until_assets(&mut download).files;
        finish(&mut download);

        assert_eq!(files, entries(&jar, |_| true));
        assert_complete(&dir, release);
        assert!(server.peak.load(Ordering::SeqCst) >= 3);
    }

    #[test]
    fn a_wrong_hint_falls_back_to_the_central_directory() {
        let jar = sample_jar();
        let fonts = font_files(&Directory::of(&jar).unwrap(), &[(0, &jar)]).unwrap();
        let server = serve(&jar, JSON, Behaviour::default());
        let wrong_crc = {
            let mut hint = hint(&jar);
            hint.fonts[0].crc32 ^= 1;
            hint_text(&hint)
        };
        let shifted = {
            let mut hint = hint(&jar);
            hint.fonts.iter_mut().for_each(|font| font.offset += 3);
            hint_text(&hint)
        };
        let overlong = {
            let mut hint = hint(&jar);
            hint.fonts[0].span += 7;
            hint_text(&hint)
        };
        let other_jar = {
            let mut hint = hint(&jar);
            hint.jar_sha1 = RELEASE.jar.sha1.to_owned();
            hint_text(&hint)
        };
        for (name, hint, deliveries) in [
            ("wrong-crc", wrong_crc, 1),
            ("shifted", shifted, 1),
            ("overlong", overlong, 2),
            ("other-jar", other_jar, 1),
            ("garbled", "{".to_owned(), 1),
            ("missing", String::new(), 1),
        ] {
            let release = release(&jar, &server.url, hint);
            let dir = scratch(name);
            let mut download = into_dir(release, &dir, 2);
            let Run {
                files,
                fonts: delivered,
                ..
            } = until_assets(&mut download);
            finish(&mut download);

            assert_eq!(files, entries(&jar, |_| true), "{name}");
            assert_eq!(delivered.len(), deliveries, "{name}");
            assert_eq!(
                font_names(delivered.last().unwrap()),
                font_names(&fonts),
                "{name}"
            );
            assert_eq!(delivered.last(), Some(&fonts), "{name}");
            assert_complete(&dir, release);
        }
        const { assert!(FONTS > HINTED_FONTS) };
    }

    #[test]
    fn a_server_ignoring_range_still_yields_the_jar() {
        let jar = sample_jar();
        let server = serve(
            &jar,
            JSON,
            Behaviour {
                ignore_range: true,
                ..Behaviour::default()
            },
        );
        let release = release(&jar, &server.url, hint_text(&hint(&jar)));
        let dir = scratch("no-range");

        let mut download = into_dir(release, &dir, 4);
        let files = until_assets(&mut download).files;
        finish(&mut download);

        assert_eq!(files, entries(&jar, |_| true));
        assert_complete(&dir, release);
    }

    #[test]
    fn a_corrupt_part_is_fetched_again() {
        let jar = sample_jar();
        let server = serve(&jar, JSON, Behaviour::default());
        let release = release(&jar, &server.url, hint_text(&hint(&jar)));
        let dir = scratch("corrupt");
        fs::write(dir.join("sample.jar.part"), vec![0x5a; jar.len()]).unwrap();
        fs::write(
            dir.join("sample.jar.part.ranges"),
            format!("0 {}\n", jar.len()),
        )
        .unwrap();

        let mut download = into_dir(release, &dir, 2);
        let files = until_assets(&mut download).files;
        finish(&mut download);

        assert_eq!(files, entries(&jar, |_| true));
        assert_complete(&dir, release);
    }

    #[test]
    fn a_restart_resumes_from_the_sidecar() {
        let jar = sample_jar();
        let server = serve(
            &jar,
            JSON,
            Behaviour {
                delay: Duration::from_millis(20),
                ..Behaviour::default()
            },
        );
        let release = release(&jar, &server.url, hint_text(&hint(&jar)));
        let dir = scratch("restart");

        let first = until_assets(&mut into_dir(release, &dir, 2)).files;
        let before = server.requests.lock().unwrap().len();
        let held = load_ranges(&dir.join("sample.jar.part.ranges"), jar.len() as u64);
        let mut download = into_dir(release, &dir, 2);
        let Run {
            files: second,
            fonts: delivered,
            ..
        } = until_assets(&mut download);
        finish(&mut download);

        assert_eq!(first, second);
        assert_eq!(delivered.len(), 1);
        assert!(held.covers(&Directory::of(&jar).unwrap().spans(|_| true)));
        let again: Vec<u32> = server.requests.lock().unwrap()[before..]
            .iter()
            .map(|range| group_of(&jar, range))
            .collect();
        assert!(again.iter().all(|&group| group == REST), "{again:?}");
        assert_complete(&dir, release);
    }

    #[test]
    fn get_returns_the_body_of_an_existing_path() {
        let server = serve(&sample_jar(), JSON, Behaviour::default());

        assert_eq!(get(&format!("{}/sample.json", server.url)).unwrap(), JSON);
    }

    #[test]
    fn get_fails_a_missing_path_after_one_attempt() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/missing.json", listener.local_addr().unwrap());
        let attempts = Arc::new(AtomicUsize::new(0));
        let counted = attempts.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::SeqCst);
                let mut head = [0; 1024];
                let _ = stream.read(&mut head);
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });

        let error = get(&url).unwrap_err().to_string();

        assert!(error.contains("404"), "{error}");
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_backoff_waits_the_delay_it_was_given_and_doubles_it() {
        let mut backoff = Backoff::new(Duration::from_millis(7));

        let first = backoff.failed("unreachable");
        let started = Instant::now();
        backoff.wait();
        let waited = started.elapsed();
        let second = backoff.failed("unreachable");

        assert!(waited >= Duration::from_millis(7), "{waited:?}");
        assert_eq!(
            [first, second],
            [
                "unreachable; retrying in 7ms",
                "unreachable; retrying in 14ms"
            ]
        );
    }

    mod jar {
        use super::*;

        #[test]
        fn prism_launcher_jar_path_matches_layout() {
            let base = Path::new("/launcher-root");
            let id = RELEASE.id;
            assert_eq!(
                prism_launcher_jar(base, id),
                base.join(format!(
                    "PrismLauncher/libraries/com/mojang/minecraft/{id}/minecraft-{id}-client.jar"
                ))
            );
            #[cfg(windows)]
            if let Some(appdata) = std::env::var_os("APPDATA") {
                assert!(
                    candidates().contains(&prism_launcher_jar(Path::new(&appdata), RELEASE.id))
                );
            }
        }

        #[test]
        fn the_font_hint_matches_the_pinned_jar() {
            let jar = locate(&candidates(), &RELEASE.jar, &Progress::default()).expect(
            "a pinned client jar installed by a launcher, or downloaded by one run of the client",
        );
            let generated = FontHint::of(&jar, RELEASE.jar.sha1).unwrap();
            assert_eq!(
                serde_json::from_str::<FontHint>(RELEASE.font_hint).unwrap(),
                generated,
                "src/font_hint.json does not match the pinned jar; the update tool rewrites it"
            );
        }

        #[test]
        fn the_web_plan_fetches_the_pinned_jar_without_its_directory() {
            use crate::schedule::Reach;
            use crate::schedule::tests::fetch;
            use crate::{is_resource, is_web_resource};

            let jar = locate(&candidates(), &RELEASE.jar, &Progress::default()).expect(
                "a pinned client jar installed by a launcher, or downloaded by one run of the client",
            );
            let whole = fetch(&jar, &RELEASE, Reach::Whole);
            let web = fetch(&jar, &RELEASE, Reach::Web);
            println!(
                "whole: {} bytes in {} requests; web: {} bytes in {} requests; hint: {} bytes",
                whole.bytes(),
                whole.requests.len(),
                web.bytes(),
                web.requests.len(),
                RELEASE.font_hint.len()
            );

            let directory_start = Directory::of(&jar).unwrap().start();
            assert!(
                web.requests
                    .iter()
                    .all(|range| range.end <= directory_start)
            );
            let mut expected: Files = whole
                .files
                .into_iter()
                .filter(|(name, _)| is_resource(name) && is_web_resource(name))
                .collect();
            let mut fetched = web.files;
            expected.sort();
            fetched.sort();
            assert!(
                expected == fetched,
                "the hint covers the same files the directory yields"
            );
        }
    }

    mod online {
        use super::*;

        #[test]
        fn downloads_the_pinned_jar() {
            let _ = tracing_subscriber::fmt()
                .with_max_level(tracing::Level::DEBUG)
                .with_test_writer()
                .try_init();
            let workers = std::env::var("MCRS_JAR_WORKERS")
                .ok()
                .and_then(|workers| workers.parse().ok())
                .unwrap_or(WORKERS);
            let dir = std::env::temp_dir().join("mcrs-client-jar-download");
            if dir.join(format!("{}.jar", RELEASE.id)).exists() {
                fs::remove_dir_all(&dir).unwrap();
            }
            let held = load_ranges(
                &dir.join(format!("{}.jar.part.ranges", RELEASE.id)),
                RELEASE.jar.size,
            );
            println!(
                "{} holds {} bytes before the run: {held:?}",
                dir.display(),
                held.len()
            );
            let started = Instant::now();
            let mut download = into_dir(&RELEASE, &dir, workers);
            let mut fonts_in = false;
            let needed = loop {
                let stepped = download.step().unwrap();
                if stepped.fonts.is_some() && !fonts_in {
                    fonts_in = true;
                    println!(
                        "fonts after {:?}, {} of {} bytes in",
                        started.elapsed(),
                        stepped.done,
                        stepped.total
                    );
                }
                if let Some(files) = &stepped.assets {
                    println!(
                        "ready: {} asset files after {:?} with {workers} workers",
                        files.len(),
                        started.elapsed()
                    );
                    break stepped.total;
                }
            };
            println!("{needed} bytes of the jar needed");
            finish(&mut download);
            println!("complete after {:?}", started.elapsed());

            assert_complete(&dir, &RELEASE);
        }
    }
}
