#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Tiling {
    #[default]
    ClampToEdge,
    Repeat,
    MirroredRepeat,
}
