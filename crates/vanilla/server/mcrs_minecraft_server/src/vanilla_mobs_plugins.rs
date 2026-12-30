use bevy_app::PluginGroup;
use bevy_app::PluginGroupBuilder;
use mcrs_minecraft_vanilla_mobs::ChickenPlugin;
use mcrs_minecraft_vanilla_mobs::CowPlugin;
use mcrs_minecraft_vanilla_mobs::PeacefulDespawnPlugin;
use mcrs_minecraft_vanilla_mobs::PigPlugin;
use mcrs_minecraft_vanilla_mobs::SheepPlugin;
use mcrs_minecraft_vanilla_mobs::WolfPlugin;

pub struct VanillaMobsPlugins;

impl PluginGroup for VanillaMobsPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(PigPlugin)
            .add(CowPlugin)
            .add(SheepPlugin)
            .add(ChickenPlugin)
            .add(WolfPlugin)
            .add(PeacefulDespawnPlugin)
    }
}

impl VanillaMobsPlugins {
    pub fn disable_in(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
        plugins
            .disable::<PigPlugin>()
            .disable::<CowPlugin>()
            .disable::<SheepPlugin>()
            .disable::<ChickenPlugin>()
            .disable::<WolfPlugin>()
            .disable::<PeacefulDespawnPlugin>()
    }
}
