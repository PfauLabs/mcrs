use crate::effect_queue::EffectPlugin;
use crate::worlds::Worlds;
use bevy_app::App;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;

pub trait AppCommandsExt {
    fn add_command_effect<E: Send + Sync + 'static>(
        &mut self,
        apply: fn(&mut Worlds<'_>, E),
    ) -> &mut Self;
}

impl AppCommandsExt for App {
    fn add_command_effect<E: Send + Sync + 'static>(
        &mut self,
        apply: fn(&mut Worlds<'_>, E),
    ) -> &mut Self {
        self.add_dimension_plugin(EffectPlugin { apply })
    }
}
