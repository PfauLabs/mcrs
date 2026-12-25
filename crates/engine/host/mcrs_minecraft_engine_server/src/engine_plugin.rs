use bevy_app::{App, Plugin};
use mcrs_engine_crowd::Limits;
use mcrs_minecraft_engine_edge::MuxerPlugin;
use mcrs_minecraft_engine_host::CoordinatorPlugin;

#[derive(Clone, Copy, Debug, Default)]
pub struct EnginePlugin {
    pub limits: Option<Limits>,
}

impl Plugin for EnginePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            CoordinatorPlugin,
            MuxerPlugin {
                limits: self.limits,
            },
        ));
    }
}
