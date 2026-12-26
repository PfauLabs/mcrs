use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::DVec3;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{NbtCompoundArgument, NbtCompoundText};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{Coordinates, Vec3Argument};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Feedback, Input, Worlds};
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_entity_data::{CustomName, insert_kind};
use mcrs_minecraft_engine_entity_motion::{BodyStart, mob_body};
use mcrs_minecraft_engine_mob::{Mob, MobIndex};
use mcrs_minecraft_engine_physics::first_looks;
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid, KeyedStream};
use mcrs_minecraft_entity_kind::{has_kind, is_mob};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_motion_state::TravelState;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::ResourceLocation;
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
    mobs: ResMut<'w, EffectQueue<SummonedMob>>,
    mob_index: Option<Res<'w, MobIndex>>,
    items: ResMut<'w, EffectQueue<ItemSpawnRequest>>,
    table: Option<Res<'w, ItemTable>>,
}

enum Summon {
    Mob(Option<SavedMob>),
    Item(SummonedItem),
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
    if !has_kind(entity_type) || !is_mob(entity_type) {
        return None;
    }
    Some(match nbt {
        None => (Summon::Mob(None), None),
        Some(compound) => {
            let Summoned { saved, uuid } = read_keys(compound)?;
            (Summon::Mob(Some(saved)), uuid)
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
    if matches!(summon, Summon::Mob(_)) && spawns.mob_index.is_none() {
        return Err(failed());
    }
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
        Summon::Mob(Some(saved)) => saved.custom_name.clone().map(Text::text),
        Summon::Mob(None) | Summon::Item(_) => None,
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
        Summon::Mob(saved) => output.effect(
            &mut spawns.mobs,
            SummonedMob {
                entity_type,
                position,
                uuid: EntityUuid::from_u128(uuid),
                saved,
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

fn taken(order: &mut SummonOrder, context: &VanillaContext, uuid: u128) -> bool {
    if context.lookup().body_by_uuid(uuid).is_some() {
        order.uuids.remove(&uuid);
        return true;
    }
    order.uuids.contains(&uuid)
}

#[derive(Default)]
struct SavedMob {
    no_ai: bool,
    on_ground: bool,
    custom_name: Option<String>,
    tags: Vec<String>,
}

pub(crate) struct SummonedMob {
    entity_type: EntityType,
    position: DVec3,
    uuid: EntityUuid,
    saved: Option<SavedMob>,
}

#[derive(Default)]
struct Summoned {
    saved: SavedMob,
    uuid: Option<u128>,
}

fn read_keys(compound: NbtCompound) -> Option<Summoned> {
    let mut summoned = Summoned::default();
    let saved = &mut summoned.saved;
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("UUID", NbtTag::IntArray(words)) => {
                if let [a, b, c, d] = words[..] {
                    let word = |value: i32| u128::from(value.cast_unsigned());
                    summoned.uuid = Some(word(a) << 96 | word(b) << 64 | word(c) << 32 | word(d));
                }
            }
            ("NoAI", NbtTag::Byte(value)) => saved.no_ai = value != 0,
            ("OnGround", NbtTag::Byte(value)) => saved.on_ground = value != 0,
            ("CustomName", NbtTag::String(name)) => saved.custom_name = Some(name),
            ("Tags", NbtTag::List(tags)) => {
                saved.tags = tags
                    .into_iter()
                    .filter_map(|tag| match tag {
                        NbtTag::String(tag) => Some(tag),
                        _ => None,
                    })
                    .collect();
            }
            ("NoAI" | "OnGround" | "CustomName" | "Tags" | "UUID" | "PersistenceRequired", _) => {}
            _ => return None,
        }
    }
    Some(summoned)
}

pub(crate) fn apply(worlds: &mut Worlds, summoned: SummonedMob) {
    let SummonedMob {
        entity_type,
        position,
        uuid,
        saved,
    } = summoned;
    let world = worlds.world_mut();
    let looks = match &saved {
        Some(saved) => MobLooks {
            no_ai: saved.no_ai,
            ..MobLooks::default()
        },
        None => {
            let tick = world
                .get_resource::<BirthClock>()
                .map_or(0, |clock| clock.0);
            let registries = world.get_resource::<CurrentRegistries>();
            first_looks(
                entity_type,
                &KeyedStream::new(&uuid, tick),
                registries.map(|registries| &**registries),
            )
        }
    };
    let saved = saved.unwrap_or_default();
    let mut start = BodyStart::at(position);
    start.body.flags.on_ground = saved.on_ground;
    if saved.no_ai {
        start.travel = TravelState::Closed;
    }
    let mut commands = world.commands();
    let mut entity = commands.spawn_empty();
    insert_kind(entity.reborrow(), entity_type);
    entity.try_insert((
        Mob {
            looks,
            tags: saved.tags,
        },
        CustomName(saved.custom_name.map(Text::text)),
        mob_body(uuid, start),
    ));
    world.flush();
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
