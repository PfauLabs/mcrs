use mcrs_minecraft_environment_modifier::Bounds;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeType {
    Boolean,
    TriState,
    Float,
    AngleDegrees,
    Integer,
    RgbColor,
    ArgbColor,
    MoonPhase,
    Activity,
    BedRule,
    Particle,
    BackgroundMusic,
    AmbientSounds,
    MobSpawnSettings,
    AmbientParticles,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttributeInfo {
    pub kind: AttributeType,
    pub range: Option<Bounds>,
    pub syncable: bool,
    pub positional: bool,
    pub spatially_interpolated: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Scope {
    ServerOnly,
    Global,
    Positional,
    Blended,
}

pub(crate) const fn row(kind: AttributeType, range: Option<Bounds>, scope: Scope) -> AttributeInfo {
    AttributeInfo {
        kind,
        range,
        syncable: !matches!(scope, Scope::ServerOnly),
        positional: !matches!(scope, Scope::Global),
        spatially_interpolated: matches!(scope, Scope::Blended),
    }
}
