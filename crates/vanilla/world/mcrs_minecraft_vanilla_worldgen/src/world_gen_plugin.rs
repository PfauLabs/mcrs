use bevy_app::{App, Plugin};
use mcrs_minecraft_vanilla_worldgen_noise::NoiseWorldgenPlugin;

#[derive(Clone, Copy, Debug, Default)]
pub struct WorldGenPlugin {
    pub noise: NoiseWorldgenPlugin,
}

impl Plugin for WorldGenPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(self.noise);
    }
}
