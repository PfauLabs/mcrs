use alloc::string::String;
use alloc::vec::Vec;

use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query, Res};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::EntityIndex;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Died;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_loot::{LootHost, LootRoll, LootStream};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item_entity::{Cause, ItemEntity};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_loot_condition::LootContext;
use mcrs_minecraft_loot_table::LootSource;
use mcrs_minecraft_predicate::DamageSource;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_vanilla_item_launch::{Form, Launch, ReleaseDrops};

use crate::death_loot_table::DeathLootTable;
use crate::death_loot_table::death_loot_table;
use crate::mob_death_drops::MobDeathDrops;

pub(crate) fn drop_mob_loot(
    mut deaths: MessageReader<Died>,
    rules: Res<GameRules>,
    registries: Res<CurrentRegistries>,
    index: Res<EntityIndex>,
    mobs: Query<(&EntityUuid, &EntityType, Option<&DeathLootTable>), With<Mob>>,
    mut host: LootHost,
    players: Query<(), With<Player>>,
    mut rolled: Local<Vec<Option<ItemStack>>>,
    mut name: Local<String>,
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
        let chosen = chosen.copied().unwrap_or_default();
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
            context.last_damage_player = causing.filter(|&entity| players.contains(entity));
            context.damage_source = Some(DamageSource {
                damage_type: death.source.damage_type,
                causing_entity: causing,
                direct_entity: direct,
            });
            let roll = LootRoll {
                table,
                context,
                stream: chosen.seed.map_or(
                    LootStream::Keyed(LootSource::Entity(uuid)),
                    LootStream::Seeded,
                ),
                placed: Some((death.target, death.position)),
            };
            if let Err(error) = host.roll(&roll, &mut rolled) {
                tracing::warn!("the loot table of a mob did not roll: {error}");
                rolled.clear();
            }
        }
        let stacks = rolled
            .drain(..)
            .flatten()
            .map(|value| commands.spawn_stack(value).id())
            .collect();
        let (mob, position, source) = (death.target, death.position, death.source);
        commands.queue(ReleaseDrops {
            stacks,
            event: move |stacks| MobDeathDrops {
                mob,
                uuid,
                entity_type,
                position,
                source,
                stacks,
            },
            held: |drops: &mut MobDeathDrops| &mut drops.stacks,
            launch: Launch {
                source: BirthSource::Entity(uuid),
                form: Form::Default(death.position),
                values: ItemEntity::with_pickup_delay(Cause::MobDrop.pickup_delay()),
            },
        });
    }
}
