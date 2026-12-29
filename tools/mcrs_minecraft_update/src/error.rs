use std::path::PathBuf;
use std::process::ExitStatus;

use mcrs_minecraft_client_jar::JarError;
use mcrs_minecraft_creative_report::ReportError as CreativeReportError;
use mcrs_minecraft_fixtures::FixtureError;
use mcrs_minecraft_reports::ReportError;
use mcrs_minecraft_resource::InvalidResourceLocation;
use mcrs_zip::ZipError;

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{what}: {source}")]
    Json {
        what: String,
        source: serde_json::Error,
    },
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Jar(#[from] JarError),
    #[error("{0}")]
    Zip(#[from] ZipError),
    #[error("{0}")]
    Report(#[from] ReportError),
    #[error("{0}")]
    Fixture(#[from] FixtureError),
    #[error("{}: {source}", path.display())]
    CreativeReport {
        path: PathBuf,
        source: CreativeReportError,
    },
    #[error("{file}: {source}")]
    Location {
        file: String,
        source: InvalidResourceLocation,
    },
    #[error("{}: not valid UTF-8", .0.display())]
    NotUtf8(PathBuf),
    #[error("{label}: the path holds a backslash")]
    PathBackslash { label: String },
    #[error("{label}: the path is not a plain relative path")]
    PathNotRelative { label: String },
    #[error("the jar has no {file}")]
    NoVersionFile { file: &'static str },
    #[error("{registry}: not a registry of the minecraft namespace")]
    ForeignRegistry { registry: String },
    #[error("{name}: no registry holds this tag")]
    TagWithoutRegistry { name: String },
    #[error("gradle task {task}: {source}")]
    GradleSpawn {
        task: String,
        source: std::io::Error,
    },
    #[error("gradle task {task} failed: {status}")]
    GradleFailed { task: String, status: ExitStatus },
    #[error("the data generator of the server jar: {0}")]
    GeneratorSpawn(std::io::Error),
    #[error("the data generator of the server jar failed: {0}")]
    GeneratorFailed(ExitStatus),
    #[error("{release}: {what}")]
    Table { release: String, what: String },
    #[error("releases {first} and {second} both state protocol {protocol}")]
    DuplicateProtocol {
        protocol: i32,
        first: String,
        second: String,
    },
    #[error("cargo run -p mcrs_minecraft_keys_generator: {0}")]
    KeysSpawn(std::io::Error),
    #[error("cargo run -p mcrs_minecraft_keys_generator failed: {0}")]
    KeysFailed(ExitStatus),
    #[error("git: {0}")]
    GitSpawn(std::io::Error),
    #[error("git failed: {stderr}")]
    GitFailed { stderr: String },
    #[error("git: {0}")]
    GitOutput(std::string::FromUtf8Error),
    #[error("the system names no home for the launcher directory")]
    NoLauncherDir,
    #[error("{from} to {to}: {source}", from = from.display(), to = to.display())]
    Copy {
        from: PathBuf,
        to: PathBuf,
        source: std::io::Error,
    },
    #[error("{} is not a version manifest: {source}", crate::release::MANIFEST_URL)]
    NotAManifest { source: serde_json::Error },
    #[error("{id} is not a version of {}", crate::release::MANIFEST_URL)]
    NotListed { id: String },
    #[error("the package descriptor has no client jar: {0}")]
    NoClientJar(serde_json::Error),
    #[error("the package descriptor has no server jar: {0}")]
    NoServerJar(serde_json::Error),
    #[error("the package descriptor has no asset index: {0}")]
    NoAssetIndex(serde_json::Error),
    #[error("the asset index is not an index: {0}")]
    NotAnIndex(serde_json::Error),
    #[error("the asset index has no object below {folder}")]
    NoObjectBelow { folder: &'static str },
    #[error("{url} fails its SHA-1 or size")]
    DigestMismatch { url: String },
    #[error("the version.json of the jar is not a version: {0}")]
    NotAVersion(serde_json::Error),
    #[error("the jar states version {found} but {requested} was requested")]
    VersionMismatch { found: String, requested: String },
    #[error(
        "uncommitted changes in the files this tool writes; commit or discard them, or pass --allow-dirty:\n{status}"
    )]
    DirtyTree { status: String },
    #[error("{}: the task wrote an empty file", .0.display())]
    EmptyOutput(PathBuf),
    #[error(
        "{}: the file does not match {pattern}; widen the fixture's pattern and its .gitattributes line together",
        path.display()
    )]
    UnmatchedOutput { path: PathBuf, pattern: String },
    #[error("{}: the task wrote no file", .0.display())]
    NoOutput(PathBuf),
    #[error("{}: the dump wrote no file", .0.display())]
    EmptyDump(PathBuf),
    #[error("{}: a definition directory holds no directory", .0.display())]
    DirectoryInDefinitions(PathBuf),
    #[error("{fixture}: a golden is rewritten from one named file")]
    GoldenNotNamed { fixture: String },
    #[error("state {id} names {reported} properties, the definition declares {declared}")]
    StatePropertyCount {
        id: u32,
        reported: usize,
        declared: usize,
    },
    #[error("state {id} has no value for `{property}`")]
    StateNoValue { id: u32, property: String },
    #[error("state {id}: `{property}` has no value `{value}` in the definition")]
    StateUnknownValue {
        id: u32,
        property: String,
        value: String,
    },
    #[error("{definitions} disagrees with {report} in {count} places:\n{lines}", definitions = definitions.display(), report = report.display(), count = mismatches.len(), lines = mismatches.join("\n"))]
    BlocksDisagree {
        definitions: PathBuf,
        report: PathBuf,
        mismatches: Vec<String>,
    },
    #[error("{}; run cargo run -p mcrs_minecraft_update -- block-entities", .0.join("; "))]
    BlockEntitiesDiffer(Vec<String>),
    #[error("recapture failed for {}", .0.join(", "))]
    RecaptureFailed(Vec<String>),
}

impl UpdateError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub(crate) fn json(what: impl Into<String>, source: serde_json::Error) -> Self {
        Self::Json {
            what: what.into(),
            source,
        }
    }
}
