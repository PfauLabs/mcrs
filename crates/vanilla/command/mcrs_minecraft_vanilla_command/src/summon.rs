use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::EntityCommands;
use bevy_math::{DVec3, IVec3};
use mcrs_minecraft_block::definition::{BlockDefinitions, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::block_state::{BlockState, try_resolve_state};
use mcrs_minecraft_command::{CommandLevel, Source};
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{NbtCompoundArgument, NbtCompoundText};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{Coordinates, Vec3Argument};
use mcrs_minecraft_command_effects::{Call, CommandOutput, Feedback, Input};
use mcrs_minecraft_core::{Difficulty, Look, WorldDifficulty};
use mcrs_minecraft_engine_dimension::EntityBirths;
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_item::{StackCommandsExt, spawn_stack};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_player_state::within_world_bounds;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_entity_kind::{has_kind, is_allowed_in_peaceful, is_mob, is_summonable};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_type_key::registry_keys::ENTITY_TYPE;
use mcrs_minecraft_entity_value::{CustomName, Tags};
use mcrs_minecraft_falling_block::{AtLanding, Fall, ItemDrop};
use mcrs_minecraft_item::ItemHoverMap;
use mcrs_minecraft_item_entity::ItemEntity;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_tooltip::default_name;
use mcrs_minecraft_loot::registry_keys::LootTable;
use mcrs_minecraft_motion_state::{OnGround, Rotation, Transform, Velocity};
use mcrs_minecraft_nbt::BigEndian;
use mcrs_minecraft_nbt::ListRef;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt::Number;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_registries::{Named, Registries};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt, display_name};
use mcrs_minecraft_vanilla_falling_block::Falling;
use mcrs_minecraft_vanilla_item_entity::Owner;
use mcrs_minecraft_vanilla_item_launch::Thrower;
use mcrs_minecraft_vanilla_mob_loot::{DeathLootTable, DeathTable};
use mcrs_minecraft_vanilla_mobs::insert_first_setup;
use mcrs_voxel::BlockPos;
use std::num::NonZeroI64;
use uuid::Uuid;

use crate::summoned_looks::{LookKeys, boolean};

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

fn summon_entity(
    call: Call<Summoning>,
    context: VanillaContext,
    mut births: EntityBirths,
    mut output: CommandOutput,
    mut commands: Commands,
    blocks: Option<Res<Blocks>>,
    items: Option<Res<ItemTable>>,
    difficulty: Option<Res<WorldDifficulty>>,
) -> CommandResult {
    let Summoning {
        entity: name,
        pos,
        nbt,
    } = call.input;
    let entity_type = EntityType::get(name).ok_or_else(CommandFailure::failed)?;
    if !is_summonable(entity_type) {
        return Err(CommandFailure::translate(
            "entity.not_summonable",
            vec![name.to_string().into()],
        ));
    }
    let source = context.source(&call.invocation.source)?;
    let position = spawn_position(pos, &source)?;
    let peaceful =
        difficulty.is_some_and(|difficulty| difficulty.difficulty() == Difficulty::Peaceful);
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
    let registries = context.lookup().registry_lookup().registries;
    let stated = nbt.as_ref().and_then(|nbt| match nbt.get("UUID")? {
        TagRef::IntArray(words) => uuid_of(words),
        _ => None,
    });
    if stated.is_some_and(|uuid| context.lookup().is_uuid_taken(uuid)) {
        return Err(CommandFailure::translate(
            "commands.summon.failed.uuid",
            vec![],
        ));
    }
    let born = births.born(&BirthSource::Command {
        spawn: BlockPos::from(position),
        source: BlockPos::from(source.position),
    });
    let uuid = stated.map_or(born, EntityUuid::from_u128);
    let mut summoned = Summoned::new(commands.spawn(uuid), position);
    let read = match entity_type {
        EntityType::FallingBlock => {
            blocks.and_then(|blocks| summoned.read_falling_block(nbt.unwrap_or_default(), &blocks))
        }
        EntityType::Item => nbt
            .zip(items)
            .and_then(|(nbt, table)| summoned.read_item(nbt, &table, registries?)),
        _ if has_kind(entity_type) && is_mob(entity_type) => {
            if nbt.is_none() {
                let entity = summoned.entity.reborrow();
                insert_first_setup(entity, entity_type, &uuid, births.tick(), registries);
            }
            summoned.read_mob(nbt.unwrap_or_default(), entity_type, registries)
        }
        _ => None,
    };
    if read.is_none() {
        summoned.entity.despawn();
        return Err(failed());
    }
    let name = display_name(entity_type, Uuid::from_u128(uuid.as_u128()), summoned.name);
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

struct Summoned<'a> {
    entity: EntityCommands<'a>,
    transform: Transform,
    name: Option<Text>,
}

impl<'a> Summoned<'a> {
    fn new(entity: EntityCommands<'a>, position: DVec3) -> Self {
        Self {
            entity,
            transform: Transform {
                translation: position,
                ..Transform::IDENTITY
            },
            name: None,
        }
    }

    fn read_key(&mut self, key: &str, tag: NbtTag) -> Option<()> {
        match (key, tag) {
            ("Rotation", tag) => self.transform.rotation = rotation(tag.view()),
            ("Motion", tag) => {
                self.entity.insert(Velocity(velocity(tag.view())));
            }
            ("OnGround", tag) => {
                self.entity.insert(OnGround(boolean(tag.view())));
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
                        NbtTag::String(tag) => Some(tag.into()),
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
                    self.entity.insert(NoAi(boolean(tag.view())));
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
                    loot.seed = seed
                        .as_number()
                        .and_then(|seed| NonZeroI64::new(seed.floor_to_i64()));
                }
                ("PersistenceRequired" | "DeathLootTable", _) => {}
                (key, tag) => looks
                    .read(key, tag.view(), entity_type, registries)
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
        self.entity.insert((entity_type, self.transform, Mob));
        Some(())
    }

    fn read_item(
        &mut self,
        compound: NbtCompound,
        table: &ItemTable,
        registries: &Registries,
    ) -> Option<()> {
        let names = RegistryNames::new(registries, table);
        let mut stack = None;
        let mut values = ItemEntity::default();
        for (key, tag) in compound {
            match (key.as_str(), tag) {
                ("Item", NbtTag::Compound(saved)) => {
                    stack = Some(ItemStack::normalize(
                        read_saved(&saved, &names).ok()?,
                        table,
                    ));
                }
                ("Age", tag) => set_short(&mut values.age, tag.view()),
                ("PickupDelay", tag) => set_short(&mut values.pickup_delay, tag.view()),
                ("Health", tag) => set_short(&mut values.health, tag.view()),
                ("Owner", NbtTag::IntArray(words)) => {
                    if let Some(owner) = uuid_of(words.view()) {
                        self.entity.insert(Owner(owner));
                    }
                }
                ("Thrower", NbtTag::IntArray(words)) => {
                    if let Some(thrower) = uuid_of(words.view()) {
                        self.entity.insert(Thrower(thrower));
                    }
                }
                ("Item" | "Owner" | "Thrower", _) => {}
                (key, tag) => self.read_key(key, tag)?,
            }
        }
        let stack = stack?;
        self.name = self.name.take().or_else(|| default_name(&stack, table));
        self.entity
            .queue_silenced(move |entity: EntityWorldMut| spawn_stack(entity, stack))
            .drop_at(self.transform.translation)
            .insert((self.transform, values));
        Some(())
    }

    fn read_falling_block(
        &mut self,
        compound: NbtCompound,
        blocks: &BlockDefinitions,
    ) -> Option<()> {
        let mut fall = Fall {
            carried: blocks.default_state_of(Block::Sand.id()),
            item_drop: ItemDrop::Allowed,
            at_landing: AtLanding::Settle,
            start: IVec3::ZERO,
        };
        let mut start_age = 0;
        for (key, tag) in compound {
            match (key.as_str(), tag) {
                ("BlockState", tag) => {
                    let state = from_tag::<BlockState>(tag).ok();
                    if let Some(state) = state.and_then(|state| try_resolve_state(blocks, &state)) {
                        fall.carried = state;
                    }
                }
                ("Time", tag) => start_age = tag.as_number().map_or(0, Number::floor_to_i32),
                ("DropItem", tag) => {
                    if tag.as_number().is_some_and(|drop| !drop.floor_to_bool()) {
                        fall.item_drop = ItemDrop::Cancelled;
                    }
                }
                ("CancelDrop", tag) => {
                    if boolean(tag.view()) {
                        fall.at_landing = AtLanding::Break;
                    }
                }
                (key, tag) => self.read_key(key, tag)?,
            }
        }
        if self.name.is_none() {
            let block = Block::from_id(blocks.block_index(fall.carried)?)?.location();
            let block = format!("block.{}.{}", block.namespace(), block.path());
            self.name = Some(Text::translate(
                "entity.minecraft.falling_block_type",
                vec![Text::translate(block, vec![])],
            ));
        }
        self.entity
            .insert((self.transform, Falling { fall, start_age }));
        Some(())
    }
}

fn set_short(value: &mut i16, tag: TagRef<'_>) {
    if let Some(number) = tag.as_number() {
        *value = number.floor_to_i16();
    }
}

const MAX_SAVED_SPEED: f64 = 10.0;

fn velocity(tag: TagRef<'_>) -> DVec3 {
    let mut axes = numbers(tag).map(Number::to_f64);
    let (Some(x), Some(y), Some(z)) = (axes.next(), axes.next(), axes.next()) else {
        return DVec3::ZERO;
    };
    let velocity = DVec3::new(x, y, z);
    if velocity.is_nan() {
        return DVec3::ZERO;
    }
    let kept = velocity.abs().cmple(DVec3::splat(MAX_SAVED_SPEED));
    DVec3::select(kept, velocity, DVec3::ZERO)
}

fn numbers(tag: TagRef<'_>) -> impl Iterator<Item = Number> {
    tag.as_list()
        .into_iter()
        .flat_map(ListRef::iter)
        .filter_map(TagRef::as_number)
}

fn rotation(tag: TagRef<'_>) -> Rotation {
    let mut angles = numbers(tag).map(Number::to_f32);
    match (angles.next(), angles.next()) {
        (Some(yaw), Some(pitch)) => Rotation::default().store(Look { yaw, pitch }.remainder_yaw()),
        _ => Rotation::default(),
    }
}

fn uuid_of(words: BigEndian<'_, 4>) -> Option<u128> {
    let bytes = words.as_chunks().as_flattened().try_into().ok()?;
    Some(u128::from_be_bytes(bytes))
}
