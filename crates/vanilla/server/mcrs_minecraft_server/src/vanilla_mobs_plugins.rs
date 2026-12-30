use bevy_app::PluginGroup;
use bevy_app::PluginGroupBuilder;
use mcrs_minecraft_vanilla_mobs::CaveSpiderPlugin;
use mcrs_minecraft_vanilla_mobs::ChickenPlugin;
use mcrs_minecraft_vanilla_mobs::CowPlugin;
use mcrs_minecraft_vanilla_mobs::CreeperPlugin;
use mcrs_minecraft_vanilla_mobs::IronGolemPlugin;
use mcrs_minecraft_vanilla_mobs::MooshroomPlugin;
use mcrs_minecraft_vanilla_mobs::PeacefulDespawnPlugin;
use mcrs_minecraft_vanilla_mobs::PigPlugin;
use mcrs_minecraft_vanilla_mobs::PolarBearPlugin;
use mcrs_minecraft_vanilla_mobs::SheepPlugin;
use mcrs_minecraft_vanilla_mobs::SpiderPlugin;
use mcrs_minecraft_vanilla_mobs::WolfPlugin;

pub struct VanillaMobsPlugins;

impl PluginGroup for VanillaMobsPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(PigPlugin)
            .add(CowPlugin)
            .add(MooshroomPlugin)
            .add(SheepPlugin)
            .add(ChickenPlugin)
            .add(WolfPlugin)
            .add(SpiderPlugin)
            .add(CaveSpiderPlugin)
            .add(CreeperPlugin)
            .add(PolarBearPlugin)
            .add(IronGolemPlugin)
            .add(PeacefulDespawnPlugin)
    }
}

impl VanillaMobsPlugins {
    pub fn disable_in(plugins: PluginGroupBuilder) -> PluginGroupBuilder {
        plugins
            .disable::<PigPlugin>()
            .disable::<CowPlugin>()
            .disable::<MooshroomPlugin>()
            .disable::<SheepPlugin>()
            .disable::<ChickenPlugin>()
            .disable::<WolfPlugin>()
            .disable::<SpiderPlugin>()
            .disable::<CaveSpiderPlugin>()
            .disable::<CreeperPlugin>()
            .disable::<PolarBearPlugin>()
            .disable::<IronGolemPlugin>()
            .disable::<PeacefulDespawnPlugin>()
    }
}
