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
use mcrs_minecraft_engine_dimension::{EntityBirths, EntityIndex};
use mcrs_minecraft_engine_entity_data::{CustomName, insert_kind};
use mcrs_minecraft_engine_entity_motion::{BodyStart, mob_body};
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_physics::{FirstSetup, first_setup};
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid, KeyedStream};
use mcrs_minecraft_entity_kind::{has_kind, is_mob};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_item_entity::{ItemEntity, Start};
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
use mcrs_minecraft_vanilla_item_launch::{Form, ItemEntityCommandsExt, Launch, Owner, Thrower};
use mcrs_voxel::BlockPos;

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
pub(crate) struct SummonOrder(BirthSequences);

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
    index: Res<'w, EntityIndex>,
    mobs: Option<ResMut<'w, EffectQueue<SummonedMob>>>,
    items: ResMut<'w, EffectQueue<SummonedItem>>,
    table: Option<Res<'w, ItemTable>>,
}

enum Summon {
    Mob(Option<SavedMob>),
    Item(SavedItem),
}

fn read_summon(
    entity_type: EntityType,
    nbt: Option<NbtCompound>,
    table: Option<&ItemTable>,
) -> Option<(Summon, Option<EntityUuid>)> {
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
    if matches!(summon, Summon::Mob(_)) && spawns.mobs.is_none() {
        return Err(failed());
    }
    if uuid.is_some_and(|uuid| spawns.index.get(uuid).is_some()) {
        return Err(CommandFailure::translate(
            "commands.summon.failed.uuid",
            vec![],
        ));
    }
    let birth = BirthSource::Command {
        spawn: BlockPos::from(position),
        source: BlockPos::from(source.position),
    };
    let sequence = order.0.next(births.tick(), &birth);
    let uuid = uuid.unwrap_or_else(|| births.born(&birth, sequence));
    let custom_name = match &summon {
        Summon::Mob(Some(saved)) => saved.custom_name.clone().map(Text::text),
        Summon::Mob(None) | Summon::Item(_) => None,
    };
    let name = display_name(entity_type, uuid.0, custom_name);
    match summon {
        Summon::Item(item) => output.effect(
            &mut spawns.items,
            SummonedItem {
                uuid,
                position,
                item,
            },
        ),
        Summon::Mob(saved) => output.effect(
            spawns.mobs.as_mut().ok_or_else(failed)?,
            SummonedMob {
                entity_type,
                position,
                uuid,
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

#[derive(Default)]
struct SavedMob {
    no_ai: bool,
    on_ground: bool,
    custom_name: Option<String>,
    tags: Vec<String>,
}

pub struct SummonedMob {
    entity_type: EntityType,
    position: DVec3,
    uuid: EntityUuid,
    saved: Option<SavedMob>,
}

#[derive(Default)]
struct Summoned {
    saved: SavedMob,
    uuid: Option<EntityUuid>,
}

fn read_keys(compound: NbtCompound) -> Option<Summoned> {
    let mut summoned = Summoned::default();
    let saved = &mut summoned.saved;
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("UUID", NbtTag::IntArray(words)) => {
                summoned.uuid = uuid_of(&words).map(EntityUuid::from_u128);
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

pub fn summon_mob(worlds: &mut Worlds, summoned: SummonedMob) {
    let SummonedMob {
        entity_type,
        position,
        uuid,
        saved,
    } = summoned;
    let world = worlds.world_mut();
    let setup = if let Some(saved) = &saved {
        FirstSetup {
            looks: MobLooks {
                no_ai: saved.no_ai,
                ..MobLooks::default()
            },
            attributes: None,
        }
    } else {
        let tick = world
            .get_resource::<BirthClock>()
            .map_or(0, |clock| clock.0);
        let registries = world.get_resource::<CurrentRegistries>();
        first_setup(
            entity_type,
            &KeyedStream::new(&uuid, tick),
            registries.map(|registries| &**registries),
        )
    };
    let saved = saved.unwrap_or_default();
    let mut start = BodyStart::at(position);
    start.body.flags.on_ground = saved.on_ground;
    if saved.no_ai {
        start.travel = TravelState::Closed;
    }
    let mut commands = world.commands();
    let entity = commands.spawn_empty();
    let mob = Mob {
        looks: setup.looks,
        tags: saved.tags,
    };
    let name = CustomName(saved.custom_name.map(Text::text));
    let bundle = (mob, name, mob_body(uuid, start));
    match setup.attributes {
        Some(attributes) => insert_kind(entity, entity_type, (bundle, attributes)),
        None => insert_kind(entity, entity_type, bundle),
    }
    world.flush();
}

pub(crate) struct SummonedItem {
    uuid: EntityUuid,
    position: DVec3,
    item: SavedItem,
}

pub(crate) fn summon_item(worlds: &mut Worlds, summoned: SummonedItem) {
    let SummonedItem {
        uuid,
        position,
        item,
    } = summoned;
    let world = worlds.world_mut();
    let mut commands = world.commands();
    let mut stack = commands.spawn_stack(item.stack);
    stack
        .launch(Launch {
            source: BirthSource::Entity(uuid),
            form: Form::Fixed(Start {
                position,
                velocity: DVec3::ZERO,
            }),
            values: item.values,
        })
        .try_insert(uuid);
    if let Some(owner) = item.owner {
        stack.try_insert(Owner(owner));
    }
    if let Some(thrower) = item.thrower {
        stack.try_insert(Thrower(thrower));
    }
    world.flush();
}

struct SavedItem {
    stack: ItemStack,
    values: ItemEntity,
    owner: Option<u128>,
    thrower: Option<u128>,
    uuid: Option<EntityUuid>,
}

fn read_item_keys(compound: NbtCompound, table: &ItemTable) -> Option<SavedItem> {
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
            ("UUID", NbtTag::IntArray(words)) => uuid = uuid_of(&words).map(EntityUuid::from_u128),
            ("Item" | "Age" | "PickupDelay" | "Health" | "Owner" | "Thrower" | "UUID", _) => {}
            _ => return None,
        }
    }
    Some(SavedItem {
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
