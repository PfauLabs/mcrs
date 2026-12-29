use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{NbtCompoundArgument, NbtCompoundText};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{Coordinates, Vec3Argument};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Feedback, Input, Worlds};
use mcrs_minecraft_core::{Difficulty, WorldDifficulty};
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_mob::{DeathTable, MobExtras, MobSpawnRequest, SpawnSetup};
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_entity_kind::{has_kind, is_allowed_in_peaceful, is_mob};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_tooltip::item_name;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_path::Number;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_registries::{Entries, Registries};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt, display_name};
use mcrs_minecraft_vanilla_item_launch::ItemSpawnRequest;
use mcrs_voxel::BlockPos;
use std::collections::HashSet;
use std::num::NonZeroI64;
use uuid::Uuid;

struct Summoning<'a> {
    entity: ResourceLocation<'a>,
    pos: Option<Coordinates>,
    nbt: Option<NbtCompoundText<'a>>,
}

impl Input for Summoning<'_> {
    type At<'a> = Summoning<'a>;
}

impl<'a> Summoning<'a> {
    fn new(entity: ResourceLocation<'a>) -> Self {
        Self {
            entity,
            pos: None,
            nbt: None,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct SummonOrder {
    tick: u64,
    sequences: BirthSequences,
    uuids: HashSet<u128>,
}

pub(crate) fn add(app: &mut App) {
    app.add_command("summon", |summon| {
        let mut summon = summon.requires(CommandLevel::Gamemasters);
        summon
            .arg(
                "entity",
                ResourceArgument {
                    registry: ENTITY_TYPE.location(),
                },
            )
            .runs_with(summon_entity, |(entity,), _| Summoning::new(entity))
            .arg("pos", Vec3Argument::CENTERED)
            .runs_with(summon_entity, |(entity, pos), _| Summoning {
                pos: Some(pos),
                ..Summoning::new(entity)
            })
            .arg("nbt", NbtCompoundArgument)
            .runs_with(summon_entity, |(entity, pos, nbt), _| Summoning {
                entity,
                pos: Some(pos),
                nbt: Some(nbt),
            });
    });
}

#[derive(SystemParam)]
struct Spawns<'w> {
    mobs: ResMut<'w, EffectQueue<MobSpawnRequest>>,
    items: ResMut<'w, EffectQueue<ItemSpawnRequest>>,
    table: Option<Res<'w, ItemTable>>,
    difficulty: Option<Res<'w, WorldDifficulty>>,
}

enum Summon {
    Mob {
        setup: SpawnSetup,
        extras: MobExtras,
    },
    Item(SummonedItem),
}

fn read_summon(
    entity_type: EntityType,
    nbt: Option<NbtCompound>,
    table: Option<&ItemTable>,
    loot_tables: Option<Entries<'_, LootTable>>,
) -> Option<(Summon, Option<u128>)> {
    if entity_type == EntityType::Item {
        let item = read_item_keys(nbt?, table?)?;
        let uuid = item.uuid;
        return Some((Summon::Item(item), uuid));
    }
    if !(has_kind(entity_type) && is_mob(entity_type)) {
        return None;
    }
    Some(match nbt {
        None => (
            Summon::Mob {
                setup: SpawnSetup::First,
                extras: MobExtras::default(),
            },
            None,
        ),
        Some(compound) => {
            let Summoned { extras, uuid } = read_keys(compound, loot_tables)?;
            (
                Summon::Mob {
                    setup: SpawnSetup::None,
                    extras,
                },
                uuid,
            )
        }
    })
}

fn summon_entity(
    call: Call<Summoning>,
    context: VanillaContext,
    births: EntityBirths,
    mut output: CommandOutput,
    mut spawns: Spawns,
    mut order: ResMut<SummonOrder>,
) -> CommandResult {
    let Summoning {
        entity: name,
        pos,
        nbt,
    } = call.input;
    let entity_type = EntityType::get(name).ok_or_else(CommandFailure::failed)?;
    if matches!(entity_type, EntityType::Player | EntityType::FishingBobber) {
        return Err(CommandFailure::translate(
            "entity.not_summonable",
            vec![name.to_string().into()],
        ));
    }
    let source = context.source(&call.invocation.source)?;
    let position = match pos {
        Some(coordinates) => {
            coordinates.position(source.position, source.anchor_position(), source.look())
        }
        None => source.position,
    };
    if !within_world_bounds(position) {
        return Err(CommandFailure::translate(
            "commands.summon.invalidPosition",
            vec![],
        ));
    }
    let peaceful = spawns
        .difficulty
        .as_ref()
        .is_some_and(|difficulty| difficulty.difficulty() == Difficulty::Peaceful);
    if peaceful && !is_allowed_in_peaceful(entity_type) {
        return Err(CommandFailure::translate(
            "commands.summon.failed.peaceful",
            vec![],
        ));
    }
    let failed = || CommandFailure::translate("commands.summon.failed", vec![]);
    let nbt = nbt
        .map(|text| text.read())
        .transpose()
        .map_err(|_| failed())?;
    let loot_tables = context
        .lookup()
        .registry_lookup()
        .registries
        .and_then(Registries::entries::<LootTable>);
    let (summon, uuid) =
        read_summon(entity_type, nbt, spawns.table.as_deref(), loot_tables).ok_or_else(failed)?;
    let birth = BirthSource::Command {
        spawn: BlockPos::from(position),
        source: BlockPos::from(source.position),
    };
    let uuid = claim_uuid(&mut order, &context, &births, &birth, uuid)
        .ok_or_else(|| CommandFailure::translate("commands.summon.failed.uuid", vec![]))?;
    let custom_name = match &summon {
        Summon::Mob { extras, .. } => extras
            .custom_name
            .as_ref()
            .and_then(|name| name.map(&ItemHoverMap).ok()),
        Summon::Item(item) => spawns
            .table
            .as_deref()
            .and_then(|table| item_name(&item.stack, table)),
    };
    let name = display_name(entity_type, Uuid::from_u128(uuid), custom_name);
    match summon {
        Summon::Item(item) => output.effect(
            &mut spawns.items,
            ItemSpawnRequest {
                stack: item.stack,
                position,
                key: EntityUuid::from_u128(uuid),
                values: item.values,
                owner: item.owner,
                thrower: item.thrower,
            },
        ),
        Summon::Mob { setup, extras } => output.effect(
            &mut spawns.mobs,
            MobSpawnRequest {
                entity_type,
                position,
                uuid,
                setup,
                extras,
            },
        ),
    }
    output.success(
        call.invocation,
        Text::translate("commands.summon.success", vec![name]),
        Feedback::SourceAndOperators,
    );
    Ok(1)
}

fn claim_uuid(
    order: &mut SummonOrder,
    context: &VanillaContext,
    births: &EntityBirths,
    birth: &BirthSource,
    asked: Option<u128>,
) -> Option<u128> {
    if order.tick != births.tick() {
        *order = SummonOrder {
            tick: births.tick(),
            ..SummonOrder::default()
        };
    }
    if let Some(uuid) = asked {
        if context.lookup().is_uuid_taken(uuid) {
            order.uuids.remove(&uuid);
            return None;
        }
        if order.uuids.contains(&uuid) {
            return None;
        }
    }
    let sequence = order.sequences.next(births.tick(), birth);
    let uuid = asked.unwrap_or_else(|| births.born(birth, sequence).as_u128());
    order.uuids.insert(uuid);
    Some(uuid)
}

#[derive(Default)]
struct Summoned {
    extras: MobExtras,
    uuid: Option<u128>,
}

fn read_keys(
    compound: NbtCompound,
    loot_tables: Option<Entries<'_, LootTable>>,
) -> Option<Summoned> {
    let mut summoned = Summoned::default();
    let extras = &mut summoned.extras;
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("UUID", NbtTag::IntArray(words)) => summoned.uuid = uuid_of(&words),
            ("NoAI", tag) => load(&tag, &mut extras.no_ai, |number| number.to_i8() != 0),
            ("OnGround", tag) => load(&tag, &mut extras.on_ground, |number| number.to_i8() != 0),
            ("CustomName", tag) => extras.custom_name = from_tag(tag).ok(),
            ("Tags", NbtTag::List(tags)) => {
                extras.tags = tags
                    .into_iter()
                    .filter_map(|tag| match tag {
                        NbtTag::String(tag) => Some(tag),
                        _ => None,
                    })
                    .collect();
            }
            ("DeathLootTable", NbtTag::String(table)) => {
                let key = table.parse::<ResourceKeyBuf<LootTable>>().ok()?;
                let table = loot_tables
                    .as_ref()?
                    .by_name(key.location().as_location())?;
                extras.death_loot.table = DeathTable::Table(table);
            }
            ("DeathLootTableSeed", seed) => {
                extras.death_loot.seed = NonZeroI64::new(Number::of(&seed)?.to_i64());
            }
            ("Tags" | "UUID" | "PersistenceRequired", _) => {}
            _ => return None,
        }
    }
    Some(summoned)
}

fn load<T>(tag: &NbtTag, value: &mut T, convert: impl Fn(Number) -> T) {
    if let Some(number) = Number::of(tag) {
        *value = convert(number);
    }
}

pub(crate) fn apply(worlds: &mut Worlds, request: MobSpawnRequest) {
    worlds.world_mut().write_message(request);
}

pub(crate) fn apply_item(worlds: &mut Worlds, request: ItemSpawnRequest) {
    let world = worlds.world_mut();
    if world.contains_resource::<Messages<ItemSpawnRequest>>() {
        world.write_message(request);
    }
}

struct SummonedItem {
    stack: ItemStack,
    values: ItemEntity,
    owner: Option<u128>,
    thrower: Option<u128>,
    uuid: Option<u128>,
}

fn read_item_keys(compound: NbtCompound, table: &ItemTable) -> Option<SummonedItem> {
    let mut stack = None;
    let mut values = ItemEntity::default();
    let (mut owner, mut thrower, mut uuid) = (None, None, None);
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("Item", NbtTag::Compound(saved)) => {
                stack = Some(ItemStack::normalize(read_saved(&saved, table).ok()?, table));
            }
            ("Age", tag) => load(&tag, &mut values.age, Number::to_i16),
            ("PickupDelay", tag) => load(&tag, &mut values.pickup_delay, Number::to_i16),
            ("Health", tag) => load(&tag, &mut values.health, Number::to_i16),
            ("Owner", NbtTag::IntArray(words)) => owner = uuid_of(&words),
            ("Thrower", NbtTag::IntArray(words)) => thrower = uuid_of(&words),
            ("UUID", NbtTag::IntArray(words)) => uuid = uuid_of(&words),
            ("Item" | "Owner" | "Thrower" | "UUID", _) => {}
            _ => return None,
        }
    }
    Some(SummonedItem {
        stack: stack?,
        values,
        owner,
        thrower,
        uuid,
    })
}

fn uuid_of(words: &[i32]) -> Option<u128> {
    let [a, b, c, d] = words[..] else {
        return None;
    };
    let word = |value: i32| u128::from(value.cast_unsigned());
    Some(word(a) << 96 | word(b) << 64 | word(c) << 32 | word(d))
}
