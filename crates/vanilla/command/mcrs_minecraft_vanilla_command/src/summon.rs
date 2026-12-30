use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::system::SystemParam;
use bevy_math::{DVec3, IVec3};
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::block_state::{BlockState, try_resolve_state};
use mcrs_minecraft_command::{CommandLevel, Source};
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{NbtCompoundArgument, NbtCompoundText};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{Coordinates, Vec3Argument};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Feedback, Input, Worlds};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_entity_kind::{HeadLimits, has_kind};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_entity_value::{CustomName, Tags};
use mcrs_minecraft_falling_block::{AtLanding, Fall, ItemDrop};
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_motion_state::{OnGround, Rotation, Transform};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_path::Number;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_registries::{Named, Registries};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt, display_name};
use mcrs_minecraft_vanilla_falling_block::FallingBlockSpawnRequest;
use mcrs_minecraft_vanilla_item_launch::ItemSpawnRequest;
use mcrs_minecraft_vanilla_mob_loot::{DeathLootTable, DeathTable};
use mcrs_minecraft_vanilla_mobs::insert_first_looks;
use mcrs_voxel::BlockPos;
use std::collections::HashSet;
use std::num::NonZeroI64;
use uuid::Uuid;

use crate::look_keys::{LookKeys, boolean};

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
    uuids: HashSet<u128>,
}

impl SummonOrder {
    fn claim(
        &mut self,
        stated: Option<u128>,
        birth: &BirthSource,
        births: &mut EntityBirths,
        context: &VanillaContext,
    ) -> Option<u128> {
        if self.tick != births.tick() {
            *self = Self {
                tick: births.tick(),
                ..Self::default()
            };
        }
        if let Some(uuid) = stated {
            if context.lookup().is_uuid_taken(uuid) {
                self.uuids.remove(&uuid);
                return None;
            }
            if self.uuids.contains(&uuid) {
                return None;
            }
        }
        let born = births.born(birth).as_u128();
        let uuid = stated.unwrap_or(born);
        self.uuids.insert(uuid);
        Some(uuid)
    }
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
    items: ResMut<'w, EffectQueue<ItemSpawnRequest>>,
    table: Option<Res<'w, ItemTable>>,
    falling_blocks: ResMut<'w, EffectQueue<FallingBlockSpawnRequest>>,
    falling_requests: Option<Res<'w, Messages<FallingBlockSpawnRequest>>>,
    blocks: Option<Res<'w, Blocks>>,
}

impl Spawns<'_> {
    fn falling_block_states(&self) -> Option<&BlockDefinitions> {
        self.falling_requests.as_ref()?;
        self.blocks.as_deref().map(|blocks| &**blocks)
    }
}

enum Summon {
    Item(SummonedItem),
    FallingBlock(SummonedFallingBlock),
}

const fn is_mob(entity_type: EntityType) -> bool {
    has_kind(entity_type) && HeadLimits::of(entity_type).is_some()
}

fn read_summon(
    entity_type: EntityType,
    nbt: Option<NbtCompound>,
    spawns: &Spawns,
) -> Option<(Summon, Option<u128>)> {
    if entity_type == EntityType::Item {
        let item = read_item_keys(nbt?, spawns.table.as_deref()?)?;
        let uuid = item.uuid;
        return Some((Summon::Item(item), uuid));
    }
    if entity_type == EntityType::FallingBlock {
        let blocks = spawns.falling_block_states()?;
        let summoned = read_falling_block_keys(nbt.unwrap_or_default(), blocks)?;
        let uuid = summoned.uuid;
        return Some((Summon::FallingBlock(summoned), uuid));
    }
    None
}

fn summon_entity(
    call: Call<Summoning>,
    context: VanillaContext,
    mut births: EntityBirths,
    mut output: CommandOutput,
    mut commands: Commands,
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
    let position = spawn_position(pos, &source)?;
    let failed = || CommandFailure::translate("commands.summon.failed", vec![]);
    let nbt = nbt
        .map(|text| text.read())
        .transpose()
        .map_err(|_| failed())?;
    let registries = context.lookup().registry_lookup().registries;
    let birth = BirthSource::Command {
        spawn: BlockPos::from(position),
        source: BlockPos::from(source.position),
    };
    let taken = || CommandFailure::translate("commands.summon.failed.uuid", vec![]);
    let (uuid, own_name) = if is_mob(entity_type) {
        let first_setup = nbt.is_none();
        let mut spawned = Spawned::new(commands.spawn_empty(), position);
        if spawned
            .read_mob(nbt.unwrap_or_default(), entity_type, registries)
            .is_none()
        {
            spawned.entity.despawn();
            return Err(failed());
        }
        let Some(uuid) = order.claim(spawned.uuid, &birth, &mut births, &context) else {
            spawned.entity.despawn();
            return Err(taken());
        };
        let key = EntityUuid::from_u128(uuid);
        if first_setup {
            insert_first_looks(
                spawned.entity.reborrow(),
                entity_type,
                &key,
                births.tick(),
                registries,
            );
        }
        spawned
            .entity
            .insert((entity_type, key, spawned.transform, Mob));
        (uuid, spawned.name)
    } else {
        let (summon, uuid) = read_summon(entity_type, nbt, &spawns).ok_or_else(failed)?;
        let uuid = order
            .claim(uuid, &birth, &mut births, &context)
            .ok_or_else(taken)?;
        match summon {
            Summon::Item(item) => {
                output.effect(
                    &mut spawns.items,
                    ItemSpawnRequest {
                        stack: item.stack,
                        position,
                        key: EntityUuid::from_u128(uuid),
                        values: item.values,
                        owner: item.owner,
                        thrower: item.thrower,
                    },
                );
                (uuid, None)
            }
            Summon::FallingBlock(SummonedFallingBlock {
                falling_block,
                age,
                name,
                ..
            }) => {
                output.effect(
                    &mut spawns.falling_blocks,
                    FallingBlockSpawnRequest {
                        falling_block,
                        position,
                        age,
                        key: EntityUuid::from_u128(uuid),
                    },
                );
                (uuid, Some(name))
            }
        }
    };
    let name = display_name(entity_type, Uuid::from_u128(uuid), own_name);
    output.success(
        call.invocation,
        Text::translate("commands.summon.success", vec![name]),
        Feedback::SourceAndOperators,
    );
    Ok(1)
}

fn spawn_position<L>(
    pos: Option<Coordinates>,
    source: &Source<'_, L>,
) -> Result<DVec3, CommandFailure> {
    let position = pos.map_or(source.position, |pos| {
        pos.position(source.position, source.anchor_position(), source.look)
    });
    if within_world_bounds(position) {
        Ok(position)
    } else {
        Err(CommandFailure::translate(
            "commands.summon.invalidPosition",
            vec![],
        ))
    }
}

struct Spawned<'a> {
    entity: EntityCommands<'a>,
    transform: Transform,
    uuid: Option<u128>,
    name: Option<Text>,
}

impl<'a> Spawned<'a> {
    fn new(entity: EntityCommands<'a>, position: DVec3) -> Self {
        Self {
            entity,
            transform: Transform {
                translation: position,
                ..Transform::IDENTITY
            },
            uuid: None,
            name: None,
        }
    }

    fn read_key(&mut self, key: &str, tag: NbtTag) -> Option<()> {
        match (key, tag) {
            ("UUID", NbtTag::IntArray(words)) => self.uuid = uuid_of(&words),
            ("Rotation", tag) => self.transform.rotation = rotation(&tag),
            ("OnGround", tag) => {
                self.entity.insert(OnGround(boolean(&tag)));
            }
            ("CustomName", tag) => {
                if let Ok(name) = from_tag::<mcrs_minecraft_item::Text<Named>>(tag) {
                    self.name = name.map(&ItemHoverMap).ok();
                    self.entity.insert(CustomName(Some(name)));
                }
            }
            ("Tags", NbtTag::List(tags)) => {
                let tags = tags
                    .into_iter()
                    .filter_map(|tag| match tag {
                        NbtTag::String(tag) => Some(tag),
                        _ => None,
                    })
                    .collect();
                self.entity.insert(Tags(tags));
            }
            ("UUID" | "Tags", _) => {}
            _ => return None,
        }
        Some(())
    }

    fn read_mob(
        &mut self,
        compound: NbtCompound,
        entity_type: EntityType,
        registries: Option<&Registries>,
    ) -> Option<()> {
        let mut looks = LookKeys::default();
        let mut loot = DeathLootTable::default();
        for (key, tag) in compound {
            match (key.as_str(), tag) {
                ("NoAI", tag) => {
                    self.entity.insert(NoAi(boolean(&tag)));
                }
                ("DeathLootTable", NbtTag::String(table)) => {
                    if let Some(table) = ResourceLocation::parse(&table) {
                        let tables = registries?.entries::<LootTable>()?;
                        loot.table = tables
                            .by_name(table)
                            .map_or(DeathTable::Nothing, DeathTable::Table);
                    }
                }
                ("DeathLootTableSeed", seed) => {
                    loot.seed = Number::of(&seed).and_then(|seed| NonZeroI64::new(seed.to_i64()));
                }
                ("PersistenceRequired" | "DeathLootTable", _) => {}
                (key, tag) => looks
                    .read(key, &tag, entity_type, registries)
                    .or_else(|| self.read_key(key, tag))?,
            }
        }
        let looks = MobLooks::from(looks);
        if looks != MobLooks::default() {
            self.entity.insert(looks);
        }
        if loot != DeathLootTable::default() {
            self.entity.insert(loot);
        }
        Some(())
    }
}

fn rotation(tag: &NbtTag) -> Rotation {
    let NbtTag::List(entries) = tag else {
        return Rotation::default();
    };
    let mut angles = entries.iter().filter_map(Number::of).map(Number::to_f32);
    match (angles.next(), angles.next()) {
        (Some(yaw), Some(pitch)) => Rotation::default().store(Look { yaw, pitch }.remainder_yaw()),
        _ => Rotation::default(),
    }
}

pub(crate) fn apply_item(worlds: &mut Worlds, request: ItemSpawnRequest) {
    let world = worlds.world_mut();
    if world.contains_resource::<Messages<ItemSpawnRequest>>() {
        world.write_message(request);
    }
}

pub(crate) fn apply_falling_block(worlds: &mut Worlds, request: FallingBlockSpawnRequest) {
    worlds.world_mut().write_message(request);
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

struct SummonedFallingBlock {
    falling_block: Fall,
    age: i32,
    uuid: Option<u128>,
    name: Text,
}

fn read_falling_block_keys(
    compound: NbtCompound,
    blocks: &BlockDefinitions,
) -> Option<SummonedFallingBlock> {
    let mut falling_block = Fall {
        carried: blocks.default_state_of(Block::Sand.id()),
        item_drop: ItemDrop::Allowed,
        at_landing: AtLanding::Settle,
        start: IVec3::ZERO,
    };
    let (mut age, mut uuid) = (0, None);
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("BlockState", tag) => {
                let state = from_tag::<BlockState>(tag).ok();
                if let Some(state) = state.and_then(|state| try_resolve_state(blocks, &state)) {
                    falling_block.carried = state;
                }
            }
            ("Time", tag) => age = Number::of(&tag).map_or(0, Number::to_i32),
            ("DropItem", tag) if Number::of(&tag).is_some_and(|drop| !drop.to_bool()) => {
                falling_block.item_drop = ItemDrop::Cancelled;
            }
            ("CancelDrop", tag) if boolean(&tag) => falling_block.at_landing = AtLanding::Break,
            ("UUID", NbtTag::IntArray(words)) => uuid = uuid_of(&words),
            ("DropItem" | "CancelDrop" | "UUID", _) => {}
            _ => return None,
        }
    }
    let block = Block::from_id(blocks.block_index(falling_block.carried)?)?.location();
    let block_name = format!("block.{}.{}", block.namespace(), block.path());
    Some(SummonedFallingBlock {
        falling_block,
        age,
        uuid,
        name: Text::translate(
            "entity.minecraft.falling_block_type",
            vec![Text::translate(block_name, vec![])],
        ),
    })
}

fn uuid_of(words: &[i32]) -> Option<u128> {
    let [a, b, c, d] = words[..] else {
        return None;
    };
    let word = |value: i32| u128::from(value.cast_unsigned());
    Some(word(a) << 96 | word(b) << 64 | word(c) << 32 | word(d))
}
