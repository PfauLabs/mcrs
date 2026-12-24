use bevy_state::prelude::States;

#[derive(States, Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Bootstrap,
    LoadingDataPack,
    WorldgenFreeze,
    Playing,
}
