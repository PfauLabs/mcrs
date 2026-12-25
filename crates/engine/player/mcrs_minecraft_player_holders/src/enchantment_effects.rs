use alloc::string::ToString;
use alloc::vec::Vec;
use bevy_app::App;
use bevy_app::AppExit;
use bevy_app::Plugin;
use bevy_ecs::world::World;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_enchantment_effects::EnchantmentBake;
use mcrs_minecraft_enchantment_effects::EnchantmentEffects;
use mcrs_minecraft_enchantment_effects::LootSources;
use mcrs_minecraft_enchantment_effects::bake_enchantment_effects;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnchantmentEffectsPlugin;

impl Plugin for EnchantmentEffectsPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .share::<Baked<EnchantmentEffects>>();
    }

    fn finish(&self, app: &mut App) {
        if !bake_without_fault(app.world_mut()) {
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn bake_without_fault(world: &mut World) -> bool {
    let Some(registries) = world.get_resource::<CurrentRegistries>() else {
        tracing::error!("the enchantment effects cannot be baked without the registries");
        return false;
    };
    let sources = if let (Some(blocks), Some(items), Some(loot)) = (
        world.get_resource::<Blocks>(),
        world.get_resource::<ItemTable>(),
        world.get_resource::<Baked<BakedLoot>>(),
    ) {
        Some(LootSources {
            definitions: blocks,
            items,
            named: &loot.named,
        })
    } else {
        tracing::warn!(
            "the blocks, the item table or the loot tables are missing; the effects with \
             requirements, and the damage and protection of enchantments, do not act"
        );
        None
    };
    let EnchantmentBake {
        effects,
        issues,
        unsupported,
        idle,
    } = bake_enchantment_effects(registries, sources);
    for effect in &unsupported {
        tracing::warn!("{effect}");
    }
    if !idle.is_empty() {
        let idle: Vec<_> = idle.iter().map(ToString::to_string).collect();
        tracing::warn!(
            "these actions of enchantments after an attack do nothing: {}",
            idle.join(", ")
        );
    }
    let faultless = match issues {
        Ok(issues) => {
            for issue in &issues {
                tracing::error!("{issue}");
            }
            issues.is_empty()
        }
        Err(error) => {
            tracing::error!("{error}; the requirements of the enchantments are unavailable");
            false
        }
    };
    world.insert_resource(Baked::new(effects));
    faultless
}
