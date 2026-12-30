use std::io;
use std::path::PathBuf;
use std::string::FromUtf8Error;

use mcrs_minecraft_reports::ReportError;
use mcrs_minecraft_resource::InvalidResourceLocation;
use thiserror::Error;

use crate::item_shapes::DELTAS;
use crate::shape_file::SHAPES;

#[derive(Debug, Error)]
pub enum KeysError {
    #[error(transparent)]
    Report(#[from] ReportError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("cargo metadata: {0}")]
    CargoSpawn(io::Error),
    #[error("cargo metadata failed: {stderr}")]
    CargoFailed { stderr: String },
    #[error("cargo metadata: {0}")]
    CargoOutput(serde_json::Error),
    #[error("{}: the manifest is outside the workspace", .0.display())]
    ManifestOutsideWorkspace(PathBuf),
    #[error("{krate}: not a workspace member")]
    NotWorkspaceMember { krate: String },
    #[error("{file}: not generated")]
    NotGenerated { file: String },
    #[error("{path}: rustfmt: {source}")]
    Rustfmt { path: String, source: io::Error },
    #[error("{path}: rustfmt has no stdin")]
    RustfmtNoStdin { path: String },
    #[error("{path}: rustfmt failed: {stderr}")]
    RustfmtFailed { path: String, stderr: String },
    #[error("{path}: rustfmt: {source}")]
    RustfmtOutput { path: String, source: FromUtf8Error },
    #[error("an owning crate does not declare a key module it holds:\n{}", .0.join("\n"))]
    Undeclared(Vec<String>),

    #[error("the absent fields: {source}")]
    AbsentParse { source: serde_json::Error },
    #[error("the absent fields: {name}: {path}: {source}")]
    AbsentRow {
        name: String,
        path: String,
        source: Box<KeysError>,
    },
    #[error("the shape table has no such place")]
    AbsentPath,
    #[error("the fixture and the manifest disagree on required or optional")]
    AbsentDisagrees,
    #[error("the manifest must state this constant default")]
    AbsentConstant,

    #[error("{registry}: not a registry of the minecraft namespace")]
    NotMinecraftRegistry { registry: String },
    #[error("{registry}: no module name can be made of it")]
    NoModuleName { registry: String },
    #[error("{context}: {source}")]
    BadLocation {
        context: String,
        source: InvalidResourceLocation,
    },
    #[error("{context}: {name} is not written as namespace:path")]
    LocationNotNormal { context: String, name: String },
    #[error("{registry}: {name}: no constant for namespace {namespace}")]
    NoConstantNamespace {
        registry: String,
        name: String,
        namespace: String,
    },
    #[error("{registry}: {name}: no constant for {character:?}")]
    NoConstantCharacter {
        registry: String,
        name: String,
        character: char,
    },
    #[error("{registry}: {name}: no constant name starts like this")]
    NoConstantStart { registry: String, name: String },
    #[error("{registry}: {first} and {second} are both the constant {constant}")]
    ConstantTwice {
        registry: String,
        first: String,
        second: String,
        constant: String,
    },
    #[error("{registry}: {first} and {second} are both the variant {variant}")]
    VariantTwice {
        registry: String,
        first: String,
        second: String,
        variant: String,
    },
    #[error("{registry}: {name}: protocol id {id} is outside 0..{len} or taken")]
    ProtocolIdTaken {
        registry: String,
        name: String,
        id: u16,
        len: usize,
    },

    #[error("{registry}: not a registry of datapack.json")]
    NotInDatapack { registry: String },
    #[error("{registry}: {krate} cannot own a registry")]
    CannotOwn { registry: String, krate: String },
    #[error("{registry}: owned twice")]
    OwnedTwice { registry: String },
    #[error("{first} and {second} are both named {claim}")]
    NameClaimed {
        first: String,
        second: String,
        claim: String,
    },
    #[error("{registry}: a registry of registries.json also has entries in names.json")]
    EntriesInBothReports { registry: String },
    #[error("{registry}: names.json lists no entries for it")]
    NoNamedEntries { registry: String },
    #[error("{registry}: an enum is the identity of a static registry, so its row needs the keys")]
    EnumWithoutKeys { registry: String },
    #[error("{registry}: only a static registry with entries is keyed by an enum of them")]
    EnumWithoutEntries { registry: String },
    #[error(
        "{registry}: only a static registry with entries reads its names from the registry report"
    )]
    ReportedWithoutEntries { registry: String },
    #[error("{registry}: a static registry with entries is keyed by an enum of them")]
    MarkerWithEntries { registry: String },
    #[error(
        "{registry}: {krate} owns this static registry and depends on {catalog}, so the catalog cannot list it"
    )]
    CatalogCannotList {
        registry: String,
        krate: String,
        catalog: &'static str,
    },
    #[error(
        "{registry}: {krate} lists its own static registries, so the catalog cannot read the names of this registry from the registry report"
    )]
    OwnListCannotBeReported { registry: String, krate: String },

    #[error("{definitions}: {name}: category {category} is not minecraft:")]
    RuleCategory {
        definitions: &'static str,
        name: String,
        category: String,
    },

    #[error("{definitions}: {name}: type {kind} is not in the type table")]
    EnvironmentAttributeType {
        definitions: &'static str,
        name: String,
        kind: String,
    },

    #[error("{}: no node {id}", SHAPES)]
    NoNodeAt { id: usize },
    #[error("{}: a use that reaches itself", SHAPES)]
    UseReachesItself,
    #[error("{}: {name}: no such node", SHAPES)]
    NoNodeNamed { name: String },
    #[error("{}: types: {name}: no shape", SHAPES)]
    NoComponentShape { name: String },
    #[error("{}: predicates: {name}: no shape", SHAPES)]
    NoPredicateShape { name: String },
    #[error("{}: nodes: {}: the node reaches itself with no level between", SHAPES, .path.join(", "))]
    NoLevelBetween { path: Vec<String> },
    #[error("a node that reaches itself with no level between")]
    NodeReachesItself,
    #[error("{}: {source}", SHAPES)]
    ShapeParse { source: serde_json::Error },
    #[error("{}: {section}: {name}: {source}", SHAPES)]
    InShape {
        section: &'static str,
        name: String,
        source: Box<KeysError>,
    },
    #[error("{}: nodes: {name}: more than 256 fields", SHAPES)]
    TooManyFields { name: String },
    #[error("{}: nodes: two fields give the constant {constant}", SHAPES)]
    FieldConstantTwice { constant: String },
    #[error("{path}: {source}")]
    DeltaParse {
        path: String,
        source: serde_json::Error,
    },
    #[error("{path}: the delta is for {older} and {newer}, not for the protocols of its name")]
    DeltaSchemas {
        path: String,
        older: u32,
        newer: u32,
    },
    #[error("{DELTAS}/{name}: not a delta named <n>-<n+1>.json")]
    DeltaName { name: String },
    #[error("{DELTAS}: no delta for {protocol}, but one exists below it")]
    DeltaGap { protocol: u32 },
    #[error("{DELTAS}: {protocol}: {name}: not in the registry")]
    DeltaUnknownRoot { protocol: u32, name: String },
    #[error("{DELTAS}: {protocol}: {name}: the file of the newer protocol has no such root")]
    DeltaChangesAbsent { protocol: u32, name: String },
    #[error("{DELTAS}: {protocol}: {name}: the file of the newer protocol has no such node")]
    DeltaChangesAbsentNode { protocol: u32, name: String },
    #[error("{DELTAS}: {protocol}: {name}: the file of the newer protocol has the root already")]
    DeltaAddsPresent { protocol: u32, name: String },
    #[error("{DELTAS}: {protocol}: {name}: the entry changes nothing")]
    DeltaNoOp { protocol: u32, name: String },
    #[error("a node without a slot")]
    NoSlot,
    #[error("a named node is a use of {name}")]
    NamedNodeIsUse { name: String },
    #[error("the item of a multimap is not a record")]
    MultimapItemNotRecord,
    #[error("{field}: the default is not read")]
    DefaultNotRead { field: String },
    #[error("the tag selects {expected} cases and the choice has {actual}")]
    TagCaseCount { expected: usize, actual: usize },
    #[error("the saved order is not an order of the cases")]
    SavedOrderMismatch,
    #[error("the registry {registry}: {source}")]
    BadRegistryName {
        registry: String,
        source: InvalidResourceLocation,
    },
    #[error("a keyed map with the keys {keys:?}: no roots")]
    KeyedMapRoots { keys: Vec<String> },
    #[error("{name}: no such field")]
    NoSuchField { name: String },
    #[error("{key}: two cases of a choice give the key two shapes")]
    KeyTwoShapes { key: String },
    #[error("{name}: the default refers to a field of another shape")]
    DefaultOtherShape { name: String },
    #[error("{name}: the default refers to a field with no value")]
    DefaultNoValue { name: String },
    #[error(
        "{}: the registry {registry} is not in registries.json and not in names.json",
        SHAPES
    )]
    RegistryUnlisted { registry: String },
}
