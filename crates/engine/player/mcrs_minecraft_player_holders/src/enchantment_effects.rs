use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_enchantment_effects::EnchantmentEffects;
use mcrs_minecraft_enchantment_effects::LootSources;
use mcrs_minecraft_enchantment_effects::bake_enchantment_effects;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_table::BakedLoot;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnchantmentEffectsPlugin;

impl Plugin for EnchantmentEffectsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EnchantmentEffects>().add_systems(
            FixedUpdate,
            derive_enchantment_effects
                .run_if(
                    resource_exists_and_changed::<CurrentRegistries>
                        .or_eager(resource_exists_and_changed::<BakedLoot>),
                )
                .in_set(TickSet::DomainInput),
        );
    }
}

fn derive_enchantment_effects(
    registries: Res<CurrentRegistries>,
    blocks: Option<Res<Blocks>>,
    items: Option<Res<ItemTable>>,
    loot: Option<Res<BakedLoot>>,
    mut effects: ResMut<EnchantmentEffects>,
) {
    let sources = match (&blocks, &items, &loot) {
        (Some(blocks), Some(items), Some(loot)) => Some(LootSources {
            definitions: blocks,
            items,
            named: &loot.named,
        }),
        _ => None,
    };
    let (baked, issues) = bake_enchantment_effects(&registries, sources);
    match issues {
        Ok(issues) => {
            for issue in &issues {
                tracing::error!("{issue}");
            }
        }
        Err(error) => {
            tracing::error!("{error}; the requirements of the enchantments are unavailable");
        }
    }
    effects.set_if_neq(baked);
}
