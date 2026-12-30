use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::IVec3;
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{NbtCompoundArgument, NbtCompoundText};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{Coordinates, Vec3Argument};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Feedback, Input, Worlds};
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_mob::{DeathTable, MobExtras, MobSpawnRequest, SpawnSetup};
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_falling_block::{AtLanding, Fall, ItemDrop};
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_motion_state::{Rotation, Velocity};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_path::Number;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt, display_name};
use mcrs_minecraft_vanilla_falling_block::FallingBlockSpawnRequest;
use mcrs_minecraft_vanilla_item_launch::ItemSpawnRequest;
use mcrs_voxel::{BlockPos, BlockStateId};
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
    sequences: BirthSequences,
    uuids: HashSet<u128>,
}

impl SummonOrder {
    fn claim(
        &mut self,
        stated: Option<u128>,
        birth: &BirthSource,
        births: &EntityBirths,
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
        let sequence = self.sequences.next(births.tick(), birth);
        let uuid = stated.unwrap_or_else(|| births.born(birth, sequence).as_u128());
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
    mobs: ResMut<'w, EffectQueue<MobSpawnRequest>>,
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
    Mob {
        setup: SpawnSetup,
        rotation: Rotation,
        extras: MobExtras,
    },
    Item(SummonedItem),
    FallingBlock(SummonedFallingBlock),
}

fn read_summon(
    entity_type: EntityType,
    nbt: Option<NbtCompound>,
    spawns: &Spawns,
    registries: Option<&Registries>,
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
    if !MobSpawnRequest::accepts(entity_type) {
        return None;
    }
    Some(match nbt {
        None => (
            Summon::Mob {
                setup: SpawnSetup::First,
                rotation: Rotation::default(),
                extras: MobExtras::default(),
            },
            None,
        ),
        Some(compound) => {
            let Summoned {
                rotation,
                extras,
                uuid,
            } = read_keys(compound, entity_type, registries)?;
            (
                Summon::Mob {
                    setup: SpawnSetup::None,
                    rotation,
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
            coordinates.position(source.position, source.anchor_position(), source.look)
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
    let registries = context.lookup().registry_lookup().registries;
    let (summon, uuid) = read_summon(entity_type, nbt, &spawns, registries).ok_or_else(failed)?;
    let birth = BirthSource::Command {
        spawn: BlockPos::from(position),
        source: BlockPos::from(source.position),
    };
    let uuid = order
        .claim(uuid, &birth, &births, &context)
        .ok_or_else(|| CommandFailure::translate("commands.summon.failed.uuid", vec![]))?;
    let custom_name = match &summon {
        Summon::Mob { extras, .. } => extras.custom_name.clone().map(Text::text),
        Summon::Item(_) | Summon::FallingBlock(_) => None,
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
        Summon::FallingBlock(SummonedFallingBlock {
            falling_block, age, ..
        }) => output.effect(
            &mut spawns.falling_blocks,
            FallingBlockSpawnRequest {
                falling_block,
                position,
                age,
                key: EntityUuid::from_u128(uuid),
            },
        ),
        Summon::Mob {
            setup,
            rotation,
            extras,
        } => output.effect(
            &mut spawns.mobs,
            MobSpawnRequest {
                entity_type,
                position,
                rotation,
                velocity: Velocity::default(),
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

#[derive(Default)]
struct Summoned {
    rotation: Rotation,
    extras: MobExtras,
    uuid: Option<u128>,
}

fn read_keys(
    compound: NbtCompound,
    entity_type: EntityType,
    registries: Option<&Registries>,
) -> Option<Summoned> {
    let mut summoned = Summoned::default();
    let mut looks = LookKeys::default();
    let extras = &mut summoned.extras;
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("UUID", NbtTag::IntArray(words)) => summoned.uuid = uuid_of(&words),
            ("NoAI", tag) => extras.no_ai = boolean(&tag),
            ("OnGround", tag) => extras.on_ground = boolean(&tag),
            ("Rotation", tag) => summoned.rotation = rotation(&tag),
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
                if let Some(table) = ResourceLocation::parse(&table) {
                    let tables = registries?.entries::<LootTable>()?;
                    extras.death_loot.table = tables
                        .by_name(table)
                        .map_or(DeathTable::Nothing, DeathTable::Table);
                }
            }
            ("DeathLootTableSeed", seed) => {
                extras.death_loot.seed =
                    Number::of(&seed).and_then(|seed| NonZeroI64::new(seed.to_i64()));
            }
            ("CustomName" | "Tags" | "UUID" | "PersistenceRequired" | "DeathLootTable", _) => {}
            (key, tag) => looks.read(key, &tag, entity_type, registries)?,
        }
    }
    extras.looks = looks.into();
    Some(summoned)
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

pub(crate) fn apply(worlds: &mut Worlds, request: MobSpawnRequest) {
    worlds.world_mut().write_message(request);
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
    age: u32,
    uuid: Option<u128>,
}

fn read_falling_block_keys(
    compound: NbtCompound,
    blocks: &BlockDefinitions,
) -> Option<SummonedFallingBlock> {
    let mut summoned = SummonedFallingBlock {
        falling_block: Fall {
            carried: blocks.default_state_of(Block::Sand.id()),
            item_drop: ItemDrop::Allowed,
            at_landing: AtLanding::Settle,
            start: IVec3::ZERO,
        },
        age: 0,
        uuid: None,
    };
    let falling_block = &mut summoned.falling_block;
    for (key, tag) in compound {
        match (key.as_str(), tag) {
            ("BlockState", tag) => {
                if let Some(state) = block_state(&tag, blocks) {
                    falling_block.carried = state;
                }
            }
            ("Time", tag) => {
                summoned.age = Number::of(&tag)
                    .and_then(|time| u32::try_from(time.to_i32()).ok())
                    .unwrap_or(0);
            }
            ("DropItem", tag) if Number::of(&tag).is_some_and(|drop| !drop.to_bool()) => {
                falling_block.item_drop = ItemDrop::Cancelled;
            }
            ("CancelDrop", tag) if boolean(&tag) => falling_block.at_landing = AtLanding::Break,
            ("UUID", NbtTag::IntArray(words)) => summoned.uuid = uuid_of(&words),
            ("DropItem" | "CancelDrop" | "UUID", _) => {}
            _ => return None,
        }
    }
    Some(summoned)
}

fn block_state(tag: &NbtTag, blocks: &BlockDefinitions) -> Option<BlockStateId> {
    let saved = tag.extract_compound()?;
    let block = blocks.block(saved.get_string("Name")?)?;
    let Some(properties) = saved.get_compound("Properties") else {
        return Some(block.default_state_id);
    };
    properties
        .child_tags
        .iter()
        .try_fold(block.default_state_id, |state, (property, value)| {
            block.with_text(state, property, value.extract_string()?)
        })
}

fn uuid_of(words: &[i32]) -> Option<u128> {
    let [a, b, c, d] = words[..] else {
        return None;
    };
    let word = |value: i32| u128::from(value.cast_unsigned());
    Some(word(a) << 96 | word(b) << 64 | word(c) << 32 | word(d))
}
