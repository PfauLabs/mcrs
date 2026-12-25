use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use mcrs_minecraft_damage::max_health;
use mcrs_minecraft_datapack::entry_path;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_enchantment_effects::PostAttackAction;
use mcrs_minecraft_enchantment_file::EnchantmentFile;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_engine_damage::{DamageSet, Damaged, Health, HealthRequest, HitOrigin};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_load::RegistryAdditions;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;
use mcrs_minecraft_vanilla_enchantment::{EnchantmentSet, PendingActions};

use crate::kit_command::give_kit;

pub(crate) const LIFE_STEAL: ResourceLocation<'static> = rl!("life_steal:life_steal");
pub(crate) const THORNS: ResourceLocation<'static> = rl!("minecraft:thorns");
const PACK: &str = "life_steal";
/// The part of the dealt damage that one level gives back.
const HEALED_PER_LEVEL: f32 = 0.2;

/// The enchantment as a data pack file. It has no `effects`: this plugin is its behaviour.
const DEFINITION: &str = r##"{
    "description": { "text": "Life Steal" },
    "supported_items": "#minecraft:enchantable/sharp_weapon",
    "weight": 2,
    "max_level": 3,
    "min_cost": { "base": 15, "per_level_above_first": 9 },
    "max_cost": { "base": 65, "per_level_above_first": 9 },
    "anvil_cost": 4,
    "slots": ["mainhand"]
}"##;

pub(crate) struct LifeStealPlugin;

impl Plugin for LifeStealPlugin {
    fn build(&self, app: &mut App) {
        register_enchantment(app);
        app.add_command("lifesteal", |kit| {
            kit.runs(give_kit);
        });
        // Hits and actions live in the dimension worlds.
        app.add_dimension_plugin(|app: &mut App| {
            app.add_message::<Damaged>().add_systems(
                FixedUpdate,
                (
                    keep_armour_from_thorns
                        .run_if(on_message::<Damaged>)
                        .in_set(EnchantmentSet::Filter),
                    // All hits of the tick have applied, and the health requests have not.
                    steal_life
                        .run_if(on_message::<Damaged>)
                        .in_set(TickSet::WorldWrite)
                        .after(DamageSet::Report)
                        .before(DamageSet::Requests),
                ),
            );
        });
    }
}

// The pack is in the binary, so the server reads no file for it.
fn register_enchantment(app: &mut App) {
    let mut additions = app.world_mut().get_resource_or_init::<RegistryAdditions>();
    additions.embedded_packs.push(PACK.to_owned());
    additions.files.insert(
        PACK,
        entry_path("enchantment", &ResourceLocationBuf::from(LIFE_STEAL)),
        DEFINITION,
    );
}

// The id of an enchantment is a property of the loaded registries, not a constant.
pub(crate) fn enchantment_id(
    registries: &CurrentRegistries,
    name: ResourceLocation<'static>,
) -> Option<Id<Enchantment>> {
    registries.registry::<EnchantmentFile>()?.by_name(name)
}

fn keep_armour_from_thorns(
    mut pending: ResMut<PendingActions>,
    registries: Res<CurrentRegistries>,
) {
    let Some(thorns) = enchantment_id(&registries, THORNS) else {
        return;
    };
    pending.retain(|queued| {
        queued.enchantment != thorns || !matches!(queued.action, PostAttackAction::Wear { .. })
    });
}

struct Stolen {
    attacker: Entity,
    health: f32,
}

fn steal_life(
    mut hits: MessageReader<Damaged>,
    stacks: Stacks,
    registries: Res<CurrentRegistries>,
    attackers: Query<(&Health, &Attributes)>,
    mut stolen: Local<Vec<Stolen>>,
    mut requests: MessageWriter<HealthRequest>,
) {
    let Some(life_steal) = enchantment_id(&registries, LIFE_STEAL) else {
        hits.clear();
        return;
    };
    for hit in hits.read() {
        let HitOrigin::Attack {
            attacker,
            weapon: Some(weapon),
        } = hit.origin
        else {
            continue;
        };
        let Some(view) = stacks.view(weapon) else {
            continue;
        };
        let Some(enchantments): Option<Enchantments<'_>> = view.get() else {
            continue;
        };
        let Some(entry) = enchantments
            .iter()
            .find(|entry| entry.enchantment == life_steal)
        else {
            continue;
        };
        let dealt = hit.report.health + hit.report.absorption;
        let health = dealt * HEALED_PER_LEVEL * f32::from(entry.level.get());
        // A sweep gives several hits, and `set` needs their sum in one request.
        match stolen.iter_mut().find(|held| held.attacker == attacker) {
            Some(held) => held.health += health,
            None => stolen.push(Stolen { attacker, health }),
        }
    }
    for Stolen { attacker, health } in stolen.drain(..) {
        let Ok((current, attributes)) = attackers.get(attacker) else {
            continue;
        };
        // A dead attacker stays dead.
        if !current.has_health() {
            continue;
        }
        let current = current.state().health;
        let healed = (current + health).min(max_health(attributes.instances()));
        if healed > current {
            requests.write(HealthRequest::set(attacker, healed));
        }
    }
}
