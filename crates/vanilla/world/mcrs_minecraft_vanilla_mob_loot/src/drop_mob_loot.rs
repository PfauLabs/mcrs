use alloc::string::String;
use alloc::vec::Vec;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query, Res};
use bevy_ecs::world::World;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_item::{Placement, spawn_stack};
use mcrs_minecraft_engine_mob::{EntityIndex, Mob};
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item_entity::{Cause, ItemEntity};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_condition::{LootContext, LootInputs};
use mcrs_minecraft_loot_table::{BakedLoot, KeyedSeed, LootScratch};
use mcrs_minecraft_predicate::DamageSource;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_vanilla_item_launch::{Form, ItemEntityCommandsExt, Launch};
use mcrs_voxel::BlockPos;

use crate::death_loot_table::{DeathLootTable, death_loot_table};
use crate::mob_death_drops::MobDeathDrops;
use crate::mob_loot_world::{MobLootWorld, Subject};

pub(crate) fn drop_mob_loot(
    mut deaths: MessageReader<Died>,
    rules: Option<Res<GameRules>>,
    loot: Res<Baked<BakedLoot>>,
    registries: Res<CurrentRegistries>,
    seed: Res<WorldSeed>,
    time: Res<GameTime>,
    index: Res<EntityIndex>,
    mobs: Query<(&EntityUuid, &EntityType, Option<&DeathLootTable>), With<Mob>>,
    subjects: Query<Subject>,
    mut scratch: Local<LootScratch>,
    mut rolled: Local<Vec<Option<ItemStack>>>,
    mut name: Local<String>,
    mut commands: Commands,
) {
    if !rules.is_none_or(|rules| rules.is_on(GameRule::MobDrops)) {
        deaths.clear();
        return;
    }
    let damage_types = registries
        .entries::<DamageType>()
        .map_or(0, |entries| entries.len());
    let tables = registries.entries::<LootTable>();
    for death in deaths.read() {
        let Ok((&uuid, &entity_type, chosen)) = mobs.get(death.target) else {
            continue;
        };
        rolled.clear();
        if let Some(table) = tables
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
            context.damage_source = u16::try_from(death.source.damage_type)
                .ok()
                .and_then(|number| Id::checked(number, damage_types))
                .map(|damage_type| DamageSource {
                    damage_type,
                    causing_entity: causing,
                    direct_entity: direct,
                });
            let (high, low) = uuid.0.as_u64_pair();
            let random = loot.tables.keyed_stream(KeyedSeed {
                world: seed.0,
                table,
                origin: BlockPos::from(death.position),
                tick: time.0.cast_unsigned(),
                cause: high ^ low,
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
        let drops = MobDeathDrops {
            mob: death.target,
            uuid,
            entity_type,
            position: death.position,
            source: death.source,
            stacks: Vec::new(),
            cancelled: false,
        };
        let values: Vec<ItemStack> = rolled.drain(..).flatten().collect();
        commands.queue(move |world: &mut World| release(world, drops, values));
    }
}

fn release(world: &mut World, mut drops: MobDeathDrops, values: Vec<ItemStack>) {
    drops.stacks = values
        .into_iter()
        .filter_map(|value| {
            let entity = world.spawn_empty();
            let stack = entity.id();
            spawn_stack(entity, value);
            world.get_entity(stack).is_ok().then_some(stack)
        })
        .collect();
    let mut discarded = drops.stacks.clone();
    world.trigger_ref(&mut drops);
    world.flush();
    discarded.retain(|stack| !drops.stacks.contains(stack));
    if drops.cancelled {
        discarded.append(&mut drops.stacks);
    }
    for stack in discarded {
        if has_no_place(world, stack) {
            world.despawn(stack);
        }
    }
    drops.stacks.retain(|&stack| has_no_place(world, stack));
    let launch = Launch {
        source: BirthSource::Entity(drops.uuid),
        form: Form::Default(drops.position),
        values: ItemEntity::with_pickup_delay(Cause::MobDrop.pickup_delay()),
    };
    let mut commands = world.commands();
    for stack in drops.stacks {
        commands.entity(stack).launch(launch);
    }
}

fn has_no_place(world: &World, stack: Entity) -> bool {
    Placement::of(world, stack) == Some(Placement::Nowhere)
}
