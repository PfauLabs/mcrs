use crate::data::saved_data;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::DVec3;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_block_key::registry_keys::BLOCK;
use mcrs_minecraft_command::{CommandLevel, LootKind, PermissionCheck};
use mcrs_minecraft_command_argument::{
    DimensionArgument, EntityAnchorArgument, HeightmapArgument, ResourceOrTag,
};
use mcrs_minecraft_command_argument_vanilla::{
    BlockPredicateArgument, EntityArgument, LootArgument,
};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandResult, CommandTargets, DimensionEntry, Modified, ModifyResult,
};
use mcrs_minecraft_command_coordinate::{
    BlockPosArgument, RotationArgument, SwizzleArgument, Vec3Argument,
};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, Feedback};
use mcrs_minecraft_core::LookAnchor;
use mcrs_minecraft_core::heightmap::HeightmapName;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_dimension::LevelRandom;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::LootContext;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::EntityView;
use mcrs_minecraft_vanilla_command_set::{CommandLootHost, DimensionView, unloaded};
use mcrs_minecraft_vanilla_command_set::{DeadPlayers, SelectionBuffers, select};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Test {
    Block,
    Loaded,
    Dimension,
    Entity,
    Predicate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Polarity {
    If,
    Unless,
}

impl Polarity {
    fn expects(self) -> bool {
        self == Polarity::If
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Branch {
    As,
    At,
    Positioned,
    PositionedAs,
    PositionedOver,
    Rotated,
    RotatedAs,
    Facing,
    FacingEntity,
    Align,
    Anchored,
    In,
    Condition { test: Test, polarity: Polarity },
}

#[derive(Clone, Copy)]
pub(crate) struct ConditionArgs {
    pub(crate) block_pos: ArgumentHandle<BlockPosArgument>,
    pub(crate) block: ArgumentHandle<BlockPredicateArgument>,
    pub(crate) loaded: ArgumentHandle<BlockPosArgument>,
    pub(crate) dimension: ArgumentHandle<DimensionArgument>,
    pub(crate) entities: ArgumentHandle<EntityArgument>,
    pub(crate) predicate: ArgumentHandle<LootArgument>,
}

#[derive(Clone, Copy)]
struct PositionedArgs {
    position: ArgumentHandle<Vec3Argument>,
    as_targets: ArgumentHandle<EntityArgument>,
    heightmap: ArgumentHandle<HeightmapArgument>,
}

#[derive(Clone, Copy)]
struct RotatedArgs {
    rotation: ArgumentHandle<RotationArgument>,
    as_targets: ArgumentHandle<EntityArgument>,
}

#[derive(Clone, Copy)]
struct FacingArgs {
    position: ArgumentHandle<Vec3Argument>,
    targets: ArgumentHandle<EntityArgument>,
    anchor: ArgumentHandle<EntityAnchorArgument>,
}

#[derive(Clone, Copy)]
pub(crate) struct ExecuteCommand {
    as_targets: ArgumentHandle<EntityArgument>,
    at_targets: ArgumentHandle<EntityArgument>,
    positioned: PositionedArgs,
    rotated: RotatedArgs,
    facing: FacingArgs,
    align: ArgumentHandle<SwizzleArgument>,
    anchored: ArgumentHandle<EntityAnchorArgument>,
    pub(crate) dimension: ArgumentHandle<DimensionArgument>,
    when: ConditionArgs,
    unless: ConditionArgs,
}

impl ExecuteCommand {
    pub(crate) fn condition(&self, polarity: Polarity) -> &ConditionArgs {
        match polarity {
            Polarity::If => &self.when,
            Polarity::Unless => &self.unless,
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct ExecuteView<'w, 's> {
    context: VanillaContext<'w, 's>,
    dimension: DimensionView<'w, 's>,
    random: Option<ResMut<'w, LevelRandom>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Boolean(bool),
    Count(i32),
}

impl ExecuteView<'_, '_> {
    pub(crate) fn fork(
        &self,
        call: &Call<Branch, ExecuteCommand>,
        targets: ArgumentHandle<EntityArgument>,
        found: &mut SelectionBuffers,
        output: &mut CommandOutput,
        each: impl Fn(&SourceState, EntityView<'_>) -> SourceState,
    ) -> ModifyResult {
        found.with(|out| {
            select(
                &self.context,
                &call.invocation,
                targets,
                DeadPlayers::Select,
                out,
            )?;
            for target in out.iter() {
                output.fork(each(&call.invocation.source, target));
            }
            Ok(Modified::Forked)
        })
    }

    pub(crate) fn condition(
        &mut self,
        call: &Call<Branch, ExecuteCommand>,
        test: Test,
        polarity: Polarity,
        found: &mut SelectionBuffers,
    ) -> Result<Outcome, CommandFailure> {
        let args = call.command.condition(polarity);
        let context = &self.context;
        let source = context.source(&call.invocation.source)?;
        match test {
            Test::Entity => found.with(|out| {
                select(
                    context,
                    &call.invocation,
                    args.entities,
                    DeadPlayers::Select,
                    out,
                )?;
                Ok(Outcome::Count(i32::try_from(out.len()).unwrap_or(i32::MAX)))
            }),
            Test::Dimension => {
                let named = dimension(context, call, args.dimension)?;
                Ok(Outcome::Boolean(
                    named.label == call.invocation.source.dimension,
                ))
            }
            Test::Loaded => {
                let position = context.arg(&call.invocation, args.loaded)?.position(
                    source.position,
                    source.anchor_position(),
                    source.look(),
                );
                let [x, _, z] = mcrs_minecraft_command_coordinate::block_floor(position);
                Ok(Outcome::Boolean(self.dimension.loaded(x, z)))
            }
            Test::Predicate => {
                let value = context.arg(&call.invocation, args.predicate)?;
                let checker = context
                    .lookup()
                    .loot_checker()
                    .ok_or_else(CommandFailure::failed)?;
                let mut loot = LootContext::try_new(ContextKeySet::CommandPredicate)
                    .ok_or_else(CommandFailure::failed)?;
                loot.origin = Some(source.position);
                loot.this_entity = call
                    .invocation
                    .source
                    .mob
                    .map(|mob| mob.entity)
                    .or_else(|| {
                        let session = call.invocation.source.player?;
                        context.targets().players.get(session)?.entity
                    });
                let host = CommandLootHost::new(&self.dimension, context.lookup());
                let random = self.random.as_mut().ok_or_else(CommandFailure::failed)?;
                checker
                    .test_predicate(value, &loot, &host, &mut random.0)
                    .map(Outcome::Boolean)
                    .map_err(|_| CommandFailure::failed())
            }
            Test::Block => {
                let position = context.arg(&call.invocation, args.block_pos)?.position(
                    source.position,
                    source.anchor_position(),
                    source.look(),
                );
                let pos = mcrs_minecraft_command_coordinate::block_floor(position);
                self.dimension.readable(pos)?;
                let predicate = context.arg(&call.invocation, args.block)?;
                let state = self.dimension.block_state(pos).ok_or_else(unloaded)?;
                let owner = context.lookup().blocks().and_then(|blocks| {
                    let index = blocks.0.block_index(state)?;
                    Some((index, blocks.0.entry(index)?))
                });
                let Some((index, entry)) = owner else {
                    return Ok(Outcome::Boolean(false));
                };
                let name = entry.identifier.as_str();
                let in_subject = match predicate.subject {
                    ResourceOrTag::Entry(id) => id == name,
                    ResourceOrTag::Tag(tag) => {
                        let id = u16::try_from(index.index()).ok();
                        context
                            .lookup()
                            .registry_lookup()
                            .tag_members(BLOCK.location(), tag)
                            .is_some_and(|members| id.is_some_and(|id| members.contains(&id)))
                    }
                };
                let passes = in_subject
                    && predicate.test(entry, state)
                    && predicate.test_data(|| {
                        let entry = self.dimension.block_entity(pos)?;
                        saved_data(entry).ok()
                    });
                Ok(Outcome::Boolean(passes))
            }
        }
    }

    pub(crate) fn move_to(
        &self,
        call: &Call<Branch, ExecuteCommand>,
        state: SourceState,
    ) -> ModifyResult {
        let to = dimension(&self.context, call, call.command.dimension)?;
        let targets = self.context.targets();
        let from = targets
            .dimensions
            .index_of(state.dimension)
            .and_then(|index| targets.dimensions.get(index))
            .ok_or_else(CommandFailure::failed)?;
        if to.label == from.label {
            return Ok(Modified::One(state));
        }
        let scale = from.coordinate_scale / to.coordinate_scale;
        Ok(Modified::One(SourceState {
            dimension: to.label,
            position: DVec3::new(
                state.position.x * scale,
                state.position.y,
                state.position.z * scale,
            ),
            ..state
        }))
    }

    fn positioned_over(
        &self,
        heightmap: HeightmapName,
        state: &SourceState,
    ) -> Result<SourceState, CommandFailure> {
        let [x, _, z] = mcrs_minecraft_command_coordinate::block_floor(state.position);
        if !self.dimension.loaded(x, z) {
            return Err(unloaded());
        }
        let height = self
            .dimension
            .height(heightmap, x, z)
            .ok_or_else(unloaded)?;
        Ok(SourceState {
            position: DVec3::new(state.position.x, f64::from(height), state.position.z),
            ..*state
        })
    }

    pub(crate) fn modify(
        &mut self,
        call: &Call<Branch, ExecuteCommand>,
        output: &mut CommandOutput,
        found: &mut SelectionBuffers,
    ) -> ModifyResult {
        let command = call.command;
        let context = &self.context;
        let source = context.source(&call.invocation.source)?;
        let state = || call.invocation.source.clone();
        let one = |state| Ok(Modified::One(state));
        match call.branch {
            Branch::As => self.fork(call, command.as_targets, found, output, as_target),
            Branch::At => self.fork(call, command.at_targets, found, output, |state, target| {
                at_target(context.targets(), state, target)
            }),
            Branch::PositionedAs => self.fork(
                call,
                command.positioned.as_targets,
                found,
                output,
                positioned_as_target,
            ),
            Branch::RotatedAs => self.fork(
                call,
                command.rotated.as_targets,
                found,
                output,
                rotated_as_target,
            ),
            Branch::FacingEntity => {
                let anchor = context.arg(&call.invocation, command.facing.anchor)?;
                self.fork(
                    call,
                    command.facing.targets,
                    found,
                    output,
                    |state, target| facing_target(anchor, state, source.anchor_position(), target),
                )
            }
            Branch::Positioned => one(SourceState {
                position: context
                    .arg(&call.invocation, command.positioned.position)?
                    .position(source.position, source.anchor_position(), source.look()),
                anchor: LookAnchor::Feet,
                ..state()
            }),
            Branch::PositionedOver => {
                let heightmap = context.arg(&call.invocation, command.positioned.heightmap)?;
                self.positioned_over(heightmap, &call.invocation.source)
                    .and_then(one)
            }
            Branch::Rotated => {
                let look = context
                    .arg(&call.invocation, command.rotated.rotation)?
                    .resolve(source.look());
                one(state().with_look(look))
            }
            Branch::Facing => {
                let to = context
                    .arg(&call.invocation, command.facing.position)?
                    .position(source.position, source.anchor_position(), source.look());
                one(facing_at(
                    &call.invocation.source,
                    source.anchor_position(),
                    to,
                ))
            }
            Branch::Align => {
                let state = state();
                let axes = context.arg(&call.invocation, command.align)?;
                one(SourceState {
                    position: mcrs_minecraft_command_coordinate::align(axes, state.position),
                    ..state
                })
            }
            Branch::Anchored => one(SourceState {
                anchor: context.arg(&call.invocation, command.anchored)?,
                ..state()
            }),
            Branch::In => self.move_to(call, state()),
            Branch::Condition { test, polarity } => {
                let expects = polarity.expects();
                let passes = match self.condition(call, test, polarity, found)? {
                    Outcome::Boolean(value) => value == expects,
                    Outcome::Count(count) => (count > 0) == expects,
                };
                Ok(if passes {
                    Modified::One(state())
                } else {
                    Modified::None
                })
            }
        }
    }
}

fn dimension<'a>(
    context: &'a VanillaContext,
    call: &Call<Branch, ExecuteCommand>,
    arg: ArgumentHandle<DimensionArgument>,
) -> Result<&'a DimensionEntry, CommandFailure> {
    let id = context.arg(&call.invocation, arg)?;
    context.targets().dimensions.named(id).ok_or_else(|| {
        CommandFailure::translate("argument.dimension.invalid", vec![id.to_string().into()])
    })
}

fn conditions(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
    parent: NodeId,
    execute: NodeId,
    polarity: Polarity,
) -> Result<ConditionArgs, BuildError> {
    let branch = |test| Branch::Condition { test, polarity };
    let block = registrar.literal(parent, "block").id()?;
    let block_pos = registrar.arg(block, "pos", BlockPosArgument).id()?;
    let block = registrar
        .arg(block_pos.node(), "block", BlockPredicateArgument)
        .runs(branch(Test::Block))
        .fork(execute, branch(Test::Block))
        .id()?;
    let loaded = registrar.literal(parent, "loaded").id()?;
    let loaded = registrar
        .arg(loaded, "pos", BlockPosArgument)
        .runs(branch(Test::Loaded))
        .fork(execute, branch(Test::Loaded))
        .id()?;
    let dimension = registrar.literal(parent, "dimension").id()?;
    let dimension = registrar
        .arg(dimension, "dimension", DimensionArgument)
        .runs(branch(Test::Dimension))
        .fork(execute, branch(Test::Dimension))
        .in_any_world()
        .id()?;
    let entity = registrar.literal(parent, "entity").id()?;
    let entities = registrar
        .arg(entity, "entities", EntityArgument::ENTITIES)
        .runs(branch(Test::Entity))
        .fork(execute, branch(Test::Entity))
        .in_any_world()
        .id()?;
    let predicate = registrar.literal(parent, "predicate").id()?;
    let predicate = registrar
        .arg(
            predicate,
            "predicate",
            LootArgument {
                kind: LootKind::Predicate,
                key_set: ContextKeySet::CommandPredicate,
            },
        )
        .runs(branch(Test::Predicate))
        .fork(execute, branch(Test::Predicate))
        .id()?;
    Ok(ConditionArgs {
        predicate,
        block_pos,
        block,
        loaded,
        dimension,
        entities,
    })
}

fn positioned(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
    execute: NodeId,
) -> Result<PositionedArgs, BuildError> {
    let positioned = registrar.literal(execute, "positioned").id()?;
    let position = registrar
        .arg(positioned, "pos", Vec3Argument::CENTERED)
        .modify(execute, Branch::Positioned)
        .in_any_world()
        .id()?;
    let as_node = registrar.literal(positioned, "as").id()?;
    let as_targets = registrar
        .arg(as_node, "targets", EntityArgument::ENTITIES)
        .fork(execute, Branch::PositionedAs)
        .in_any_world()
        .id()?;
    let over = registrar.literal(positioned, "over").id()?;
    let heightmap = registrar
        .arg(over, "heightmap", HeightmapArgument)
        .modify(execute, Branch::PositionedOver)
        .id()?;
    Ok(PositionedArgs {
        position,
        as_targets,
        heightmap,
    })
}

fn rotated(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
    execute: NodeId,
) -> Result<RotatedArgs, BuildError> {
    let rotated = registrar.literal(execute, "rotated").id()?;
    let rotation = registrar
        .arg(rotated, "rot", RotationArgument)
        .modify(execute, Branch::Rotated)
        .in_any_world()
        .id()?;
    let as_node = registrar.literal(rotated, "as").id()?;
    let as_targets = registrar
        .arg(as_node, "targets", EntityArgument::ENTITIES)
        .fork(execute, Branch::RotatedAs)
        .in_any_world()
        .id()?;
    Ok(RotatedArgs {
        rotation,
        as_targets,
    })
}

fn facing(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
    execute: NodeId,
) -> Result<FacingArgs, BuildError> {
    let facing = registrar.literal(execute, "facing").id()?;
    let entity = registrar.literal(facing, "entity").id()?;
    let targets = registrar
        .arg(entity, "targets", EntityArgument::ENTITIES)
        .id()?;
    let anchor = registrar
        .arg(targets.node(), "anchor", EntityAnchorArgument)
        .fork(execute, Branch::FacingEntity)
        .in_any_world()
        .id()?;
    let position = registrar
        .arg(facing, "pos", Vec3Argument::CENTERED)
        .modify(execute, Branch::Facing)
        .in_any_world()
        .id()?;
    Ok(FacingArgs {
        position,
        targets,
        anchor,
    })
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
) -> Result<ExecuteCommand, BuildError> {
    let execute = registrar
        .literal(NodeId::ROOT, "execute")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    registrar
        .literal(execute, "run")
        .redirect(NodeId::ROOT)
        .id()?;
    let when = registrar.literal(execute, "if").id()?;
    let when = conditions(registrar, when, execute, Polarity::If)?;
    let unless = registrar.literal(execute, "unless").id()?;
    let unless = conditions(registrar, unless, execute, Polarity::Unless)?;
    let as_node = registrar.literal(execute, "as").id()?;
    let as_targets = registrar
        .arg(as_node, "targets", EntityArgument::ENTITIES)
        .fork(execute, Branch::As)
        .in_any_world()
        .id()?;
    let at = registrar.literal(execute, "at").id()?;
    let at_targets = registrar
        .arg(at, "targets", EntityArgument::ENTITIES)
        .fork(execute, Branch::At)
        .in_any_world()
        .id()?;
    let positioned = positioned(registrar, execute)?;
    let rotated = rotated(registrar, execute)?;
    let facing = facing(registrar, execute)?;
    let align = registrar.literal(execute, "align").id()?;
    let align = registrar
        .arg(align, "axes", SwizzleArgument)
        .modify(execute, Branch::Align)
        .in_any_world()
        .id()?;
    let anchored = registrar.literal(execute, "anchored").id()?;
    let anchored = registrar
        .arg(anchored, "anchor", EntityAnchorArgument)
        .modify(execute, Branch::Anchored)
        .in_any_world()
        .id()?;
    let in_node = registrar.literal(execute, "in").id()?;
    let dimension = registrar
        .arg(in_node, "dimension", DimensionArgument)
        .modify(execute, Branch::In)
        .in_any_world()
        .id()?;
    Ok(ExecuteCommand {
        as_targets,
        at_targets,
        positioned,
        rotated,
        facing,
        align,
        anchored,
        dimension,
        when,
        unless,
    })
}

fn as_target(state: &SourceState, target: EntityView<'_>) -> SourceState {
    target.run_as(state)
}

fn at_target(targets: &CommandTargets, state: &SourceState, target: EntityView<'_>) -> SourceState {
    SourceState {
        dimension: target.dimension_label(targets, state.dimension),
        position: target.position(),
        ..*state
    }
    .with_look(target.look())
}

fn positioned_as_target(state: &SourceState, target: EntityView<'_>) -> SourceState {
    SourceState {
        position: target.position(),
        ..*state
    }
}

fn rotated_as_target(state: &SourceState, target: EntityView<'_>) -> SourceState {
    state.with_look(target.look())
}

fn facing_target(
    anchor: LookAnchor,
    state: &SourceState,
    from: DVec3,
    target: EntityView<'_>,
) -> SourceState {
    let to = mcrs_minecraft_command::anchored(anchor, target.position(), target.eye_height());
    facing_at(state, from, to)
}

fn facing_at(state: &SourceState, from: DVec3, to: DVec3) -> SourceState {
    state.with_look(mcrs_minecraft_command_coordinate::rotation_toward(from, to))
}

pub(crate) fn modify(
    In(call): In<Call<Branch, ExecuteCommand>>,
    mut view: ExecuteView,
    mut output: CommandOutput,
    mut found: Local<SelectionBuffers>,
) -> ModifyResult {
    view.modify(&call, &mut output, &mut found)
}

pub(crate) fn run(
    In(call): In<Call<Branch, ExecuteCommand>>,
    mut view: ExecuteView,
    mut feedback: CommandOutput,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let Branch::Condition { test, polarity } = call.branch else {
        return Err(CommandFailure::failed());
    };
    let outcome = view.condition(&call, test, polarity, &mut found)?;
    let (key, with, result) = match (outcome, polarity) {
        (Outcome::Boolean(value), _) if value == polarity.expects() => {
            ("commands.execute.conditional.pass", vec![], 1)
        }
        (Outcome::Count(count), Polarity::If) if count > 0 => (
            "commands.execute.conditional.pass_count",
            vec![count.to_string().into()],
            count,
        ),
        (Outcome::Count(0), Polarity::Unless) => ("commands.execute.conditional.pass", vec![], 1),
        (Outcome::Count(count), Polarity::Unless) => {
            return Err(CommandFailure::translate(
                "commands.execute.conditional.fail_count",
                vec![count.to_string().into()],
            ));
        }
        (Outcome::Boolean(_) | Outcome::Count(_), _) => {
            return Err(CommandFailure::translate(
                "commands.execute.conditional.fail",
                vec![],
            ));
        }
    };
    feedback.success(
        &call.invocation,
        Text::translate(key, with),
        Feedback::Source,
    );
    Ok(result)
}
