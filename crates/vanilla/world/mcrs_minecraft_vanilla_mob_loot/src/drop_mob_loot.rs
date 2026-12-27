use alloc::string::String;
use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query, Res};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_mob::{EntityIndex, Mob};
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item_entity::{Cause, ItemEntity};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_condition::{LootContext, LootInputs};
use mcrs_minecraft_loot_table::{BakedLoot, KeyedSeed, LootScratch, LootSource};
use mcrs_minecraft_predicate::DamageSource;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_vanilla_item_launch::{Form, ItemEntityCommandsExt, Launch};

use crate::death_loot_table::{DeathLootTable, death_loot_table};
use crate::mob_death_drops::MobDeathDrops;
use crate::mob_loot_world::{MobLootWorld, Subject};

pub(crate) fn drop_mob_loot(
    mut deaths: MessageReader<Died>,
    rules: Res<GameRules>,
    loot: Option<Res<Baked<BakedLoot>>>,
    registries: Res<CurrentRegistries>,
    seed: Res<WorldSeed>,
    time: Res<GameTime>,
    index: Res<EntityIndex>,
    mobs: Query<(&EntityUuid, &EntityType, Option<&DeathLootTable>), With<Mob>>,
    subjects: Query<Subject>,
    mut scratch: Local<LootScratch>,
    mut rolled: Local<Vec<Option<ItemStack>>>,
    mut name: Local<String>,
    mut spawned: Local<Vec<Entity>>,
    mut commands: Commands,
) {
    if !rules.is_on(GameRule::MobDrops) {
        deaths.clear();
        return;
    }
    let tables = registries.entries::<LootTable>();
    for death in deaths.read() {
        let Ok((&uuid, &entity_type, chosen)) = mobs.get(death.target) else {
            continue;
        };
        rolled.clear();
        if let Some(loot) = loot.as_deref()
            && let Some(table) = tables
                .as_ref()
                .and_then(|tables| death_loot_table(tables, entity_type, chosen, &mut name))
            && let Some(mut context) = LootContext::try_new(ContextKeySet::Entity)
        {
            let cause = death.source.cause;
            let causing = cause.causing.and_then(|uuid| index.get(uuid));
            let direct = cause.direct.and_then(|uuid| index.get(uuid));
            context.this_entity = Some(death.target);
            context.origin = Some(death.position);
            context.attacking_entity = causing;
            context.direct_attacking_entity = direct;
            context.last_damage_player = causing.filter(|&entity| {
                matches!(subjects.get(entity), Ok((Some(&EntityType::Player), ..)))
            });
            context.damage_source = Some(DamageSource {
                damage_type: death.source.damage_type,
                causing_entity: causing,
                direct_entity: direct,
            });
            let random = loot.tables.keyed_stream(KeyedSeed {
                world: seed.0,
                table,
                tick: time.0.cast_unsigned(),
                source: LootSource::Entity(uuid),
            });
            let outcome = random.and_then(|mut random| {
                loot.tables.roll(
                    table,
                    LootInputs {
                        named: &loot.named,
                        context: &context,
                        world: &MobLootWorld {
                            subjects: &subjects,
                            died: death.target,
                            death_position: death.position,
                        },
                    },
                    &mut random,
                    &mut scratch,
                    &mut rolled,
                )
            });
            if let Err(error) = outcome {
                tracing::warn!("the loot table of a mob did not roll: {error}");
                rolled.clear();
            }
        }
        spawned.extend(
            rolled
                .drain(..)
                .flatten()
                .map(|value| commands.spawn_stack(value).id()),
        );
        commands.trigger(MobDeathDrops {
            mob: death.target,
            uuid,
            entity_type,
            position: death.position,
            source: death.source,
            stacks: spawned.clone(),
        });
        let launch = Launch {
            source: BirthSource::Entity(uuid),
            form: Form::Default(death.position),
            values: ItemEntity::with_pickup_delay(Cause::MobDrop.pickup_delay()),
        };
        for stack in spawned.drain(..) {
            commands.entity(stack).launch_if_unplaced(launch);
        }
    }
}
