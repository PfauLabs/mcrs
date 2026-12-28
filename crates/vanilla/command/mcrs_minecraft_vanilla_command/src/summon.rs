use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{NbtCompoundArgument, NbtCompoundText};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{Coordinates, Vec3Argument};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Feedback, Input, Worlds};
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_mob::{DeathTable, MobExtras, MobSpawnRequest, SpawnSetup};
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt, display_name};
use mcrs_minecraft_vanilla_item_launch::ItemSpawnRequest;
use mcrs_voxel::BlockPos;
use std::collections::HashSet;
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
}

enum Summon {
    Mob {
        setup: SpawnSetup,
        extras: MobExtras,
        loot_table: Option<ResourceKeyBuf<LootTable>>,
    },
    Item(SummonedItem),
}

fn is_server_mob(entity_type: EntityType) -> bool {
    matches!(
        entity_type,
        EntityType::Pig
            | EntityType::Cow
            | EntityType::Sheep
            | EntityType::Chicken
            | EntityType::ZombifiedPiglin
            | EntityType::Warden
    )
}

fn read_summon(
    entity_type: EntityType,
    nbt: Option<NbtCompound>,
    table: Option<&ItemTable>,
) -> Option<(Summon, Option<u128>)> {
    if entity_type == EntityType::Item {
        let item = read_item_keys(nbt?, table?)?;
        let uuid = item.uuid;
        return Some((Summon::Item(item), uuid));
    }
    if !is_server_mob(entity_type) {
        return None;
    }
    Some(match nbt {
        None => (
            Summon::Mob {
                setup: SpawnSetup::First,
                extras: MobExtras::default(),
                loot_table: None,
            },
            None,
        ),
        Some(compound) => {
            let Summoned {
                extras,
                loot_table,
                uuid,
            } = read_keys(compound)?;
            (
                Summon::Mob {
                    setup: SpawnSetup::None,
                    extras,
                    loot_table,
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
    if entity_type == EntityType::Player {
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
    let failed = || CommandFailure::translate("commands.summon.failed", vec![]);
    let nbt = nbt
        .map(|text| text.read())
        .transpose()
        .map_err(|_| failed())?;
    let (summon, uuid) =
        read_summon(entity_type, nbt, spawns.table.as_deref()).ok_or_else(failed)?;
    if order.tick != births.tick() {
        *order = SummonOrder {
            tick: births.tick(),
            ..SummonOrder::default()
        };
    }
    if let Some(uuid) = uuid
        && taken(&mut order, &context, uuid)
    {
        return Err(CommandFailure::translate(
            "commands.summon.failed.uuid",
            vec![],
        ));
    }
    let birth = BirthSource::Command {
        spawn: BlockPos::from(position),
        source: BlockPos::from(source.position),
    };
    let sequence = order.sequences.next(births.tick(), &birth);
    let uuid = uuid.unwrap_or_else(|| births.born(&birth, sequence).as_u128());
    order.uuids.insert(uuid);
    let custom_name = match &summon {
        Summon::Mob { extras, .. } => extras.custom_name.clone().map(Text::text),
        Summon::Item(_) => None,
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
        Summon::Mob {
            setup,
            mut extras,
            loot_table,
        } => {
            if let Some(key) = loot_table {
                extras.death_loot.get_or_insert_default().table = death_table(&context, &key);
            }
            output.effect(
                &mut spawns.mobs,
                MobSpawnRequest {
                    entity_type,
                    position,
                    uuid,
                    setup,
                    extras,
                },
            );
        }
    }
    output.success(
        call.invocation,
        Text::translate("commands.summon.success", vec![name]),
        Feedback::SourceAndOperators,
    );
    Ok(1)
}

fn death_table(context: &VanillaContext, key: &ResourceKeyBuf<LootTable>) -> DeathTable {
    let table = context
        .lookup()
        .registry_lookup()
        .registries
        .and_then(Registries::entries::<LootTable>)
        .and_then(|tables| tables.by_name(key.location().as_location()));
    table.map_or_else(
        || {
            tracing::warn!("a mob drops nothing: there is no loot table {key}");
            DeathTable::Unknown
        },
        DeathTable::Table,
    )
}

fn taken(order: &mut SummonOrder, context: &VanillaContext, uuid: u128) -> bool {
    if context.lookup().is_uuid_taken(uuid) {
        order.uuids.remove(&uuid);
        return true;
    }
    order.uuids.contains(&uuid)
}

#[derive(Default)]
struct Summoned {
    extras: MobExtras,
    loot_table: Option<ResourceKeyBuf<LootTable>>,
    uuid: Option<u128>,
}

fn read_keys(compound: NbtCompound) -> Option<Summoned> {
    let mut summoned = Summoned::default();
    let extras = &mut summoned.extras;
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("UUID", NbtTag::IntArray(words)) => {
                if let [a, b, c, d] = words[..] {
                    let word = |value: i32| u128::from(value.cast_unsigned());
                    summoned.uuid = Some(word(a) << 96 | word(b) << 64 | word(c) << 32 | word(d));
                }
            }
            ("NoAI", NbtTag::Byte(value)) => extras.no_ai = value != 0,
            ("OnGround", NbtTag::Byte(value)) => extras.on_ground = value != 0,
            ("CustomName", NbtTag::String(name)) => extras.custom_name = Some(name),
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
                summoned.loot_table = table.parse().ok();
            }
            ("DeathLootTableSeed", NbtTag::Long(seed)) => {
                if seed != 0 {
                    extras.death_loot.get_or_insert_default().seed = Some(seed);
                }
            }
            (
                "NoAI"
                | "OnGround"
                | "CustomName"
                | "Tags"
                | "UUID"
                | "PersistenceRequired"
                | "DeathLootTable"
                | "DeathLootTableSeed",
                _,
            ) => {}
            _ => return None,
        }
    }
    Some(summoned)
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
            ("Age", NbtTag::Short(age)) => values.age = age,
            ("PickupDelay", NbtTag::Short(delay)) => values.pickup_delay = delay,
            ("Health", NbtTag::Short(health)) => values.health = health,
            ("Owner", NbtTag::IntArray(words)) => owner = uuid_of(&words),
            ("Thrower", NbtTag::IntArray(words)) => thrower = uuid_of(&words),
            ("UUID", NbtTag::IntArray(words)) => uuid = uuid_of(&words),
            ("Item" | "Age" | "PickupDelay" | "Health" | "Owner" | "Thrower" | "UUID", _) => {}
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
