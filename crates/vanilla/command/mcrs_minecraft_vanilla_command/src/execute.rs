use crate::data::saved_data;
use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_math::{BVec3, DVec3};
use mcrs_minecraft_block_key::registry_keys::BLOCK;
use mcrs_minecraft_command::{CommandLevel, LootKind};
use mcrs_minecraft_command_argument::{
    DimensionArgument, EntityAnchorArgument, HeightmapArgument, ResourceOrTag,
};
use mcrs_minecraft_command_argument_vanilla::{
    BlockPredicate, BlockPredicateArgument, EntityArgument, LootArgument, LootValue, Selector,
};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandResult, CommandTargets, DimensionEntry, Invocation, Modified,
    ModifyResult,
};
use mcrs_minecraft_command_coordinate::{
    BlockPosArgument, Coordinates, RotationArgument, RotationValue, SwizzleArgument, Vec3Argument,
    align, block_floor, rotation_toward,
};
use mcrs_minecraft_command_effects::{Call, CommandOutput, Feedback, Input, Path, Target};
use mcrs_minecraft_core::LookAnchor;
use mcrs_minecraft_core::heightmap::HeightmapName;
use mcrs_minecraft_engine_channel::SourceState;
use mcrs_minecraft_engine_dimension::LevelRandom;
use mcrs_minecraft_engine_loot::LootHost;
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot_condition::LootContext;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, DimensionView, EntityView, SelectionBuffers, VanillaCommands, VanillaContext,
    VanillaNode, VanillaNodesExt, select, unloaded,
};

const TARGETS: EntityArgument = EntityArgument::ENTITIES;
const PREDICATE: LootArgument = LootArgument {
    kind: LootKind::Predicate,
    key_set: ContextKeySet::CommandPredicate,
};

struct Fork<'a> {
    targets: Selector<'a>,
    each: Each,
}

#[derive(Clone, Copy)]
enum Each {
    As,
    At,
    PositionedAs,
    RotatedAs,
    Facing(LookAnchor),
}

impl Input for Fork<'_> {
    type At<'a> = Fork<'a>;
}

enum Change<'a> {
    Positioned(Coordinates),
    PositionedOver(HeightmapName),
    Rotated(RotationValue),
    Facing(Coordinates),
    Align(BVec3),
    Anchored(LookAnchor),
    In(ResourceLocation<'a>),
}

impl Input for Change<'_> {
    type At<'a> = Change<'a>;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Polarity {
    If,
    Unless,
}

struct Condition<'a> {
    polarity: Polarity,
    test: Test<'a>,
}

enum Test<'a> {
    Block {
        pos: Coordinates,
        block: BlockPredicate<'a>,
    },
    Loaded(Coordinates),
    Dimension(ResourceLocation<'a>),
    Entity(Selector<'a>),
    Predicate(LootValue<'a>),
}

impl Input for Condition<'_> {
    type At<'a> = Condition<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("execute", |execute| {
        let mut execute = execute.requires(CommandLevel::Gamemasters);
        let again = execute.target();
        execute.literal("run").redirect(Target::ROOT);
        conditions(execute.literal("if"), again, Polarity::If);
        conditions(execute.literal("unless"), again, Polarity::Unless);
        for_each(execute.literal("as"), again, Each::As);
        for_each(execute.literal("at"), again, Each::At);
        positioned(execute.literal("positioned"), again);
        rotated(execute.literal("rotated"), again);
        facing(execute.literal("facing"), again);
        execute
            .literal("align")
            .arg("axes", SwizzleArgument)
            .in_any_world()
            .modify(again, change_source, |(axes,), _| Change::Align(axes));
        execute
            .literal("anchored")
            .arg("anchor", EntityAnchorArgument)
            .in_any_world()
            .modify(again, change_source, |(anchor,), _| {
                Change::Anchored(anchor)
            });
        execute
            .literal("in")
            .arg("dimension", DimensionArgument)
            .in_any_world()
            .modify(again, change_source, |(dimension,), _| {
                Change::In(dimension)
            });
    });
}

fn for_each<'b>(mut node: VanillaNode<'_, 'b>, again: Target<'b>, each: Each) {
    node.arg("targets", TARGETS)
        .in_any_world()
        .fork(again, fork_source, move |(targets,), _| Fork {
            targets,
            each,
        });
}

fn positioned<'b>(mut positioned: VanillaNode<'_, 'b>, again: Target<'b>) {
    positioned
        .arg("pos", Vec3Argument::CENTERED)
        .in_any_world()
        .modify(again, change_source, |(pos,), _| Change::Positioned(pos));
    for_each(positioned.literal("as"), again, Each::PositionedAs);
    positioned
        .literal("over")
        .arg("heightmap", HeightmapArgument)
        .modify(again, change_source, |(heightmap,), _| {
            Change::PositionedOver(heightmap)
        });
}

fn rotated<'b>(mut rotated: VanillaNode<'_, 'b>, again: Target<'b>) {
    rotated.arg("rot", RotationArgument).in_any_world().modify(
        again,
        change_source,
        |(rotation,), _| Change::Rotated(rotation),
    );
    for_each(rotated.literal("as"), again, Each::RotatedAs);
}

fn facing<'b>(mut facing: VanillaNode<'_, 'b>, again: Target<'b>) {
    facing
        .literal("entity")
        .arg("targets", TARGETS)
        .arg("anchor", EntityAnchorArgument)
        .in_any_world()
        .fork(again, fork_source, |(targets, anchor), _| Fork {
            targets,
            each: Each::Facing(anchor),
        });
    facing
        .arg("pos", Vec3Argument::CENTERED)
        .in_any_world()
        .modify(again, change_source, |(pos,), _| Change::Facing(pos));
}

fn conditions<'b>(mut node: VanillaNode<'_, 'b>, again: Target<'b>, polarity: Polarity) {
    condition(
        node.literal("block")
            .arg("pos", BlockPosArgument)
            .arg("block", BlockPredicateArgument),
        again,
        move |(pos, block), _| Condition {
            polarity,
            test: Test::Block { pos, block },
        },
    );
    condition(
        node.literal("loaded").arg("pos", BlockPosArgument),
        again,
        move |(pos,), _| Condition {
            polarity,
            test: Test::Loaded(pos),
        },
    );
    condition(
        node.literal("dimension")
            .arg("dimension", DimensionArgument)
            .in_any_world(),
        again,
        move |(dimension,), _| Condition {
            polarity,
            test: Test::Dimension(dimension),
        },
    );
    condition(
        node.literal("entity")
            .arg("entities", TARGETS)
            .in_any_world(),
        again,
        move |(entities,), _| Condition {
            polarity,
            test: Test::Entity(entities),
        },
    );
    condition(
        node.literal("predicate").arg("predicate", PREDICATE),
        again,
        move |(predicate,), _| Condition {
            polarity,
            test: Test::Predicate(predicate),
        },
    );
}

#[track_caller]
fn condition<'b, P: Path<VanillaCommands>, K>(
    node: VanillaNode<'_, 'b, P, K>,
    again: Target<'b>,
    input: impl for<'v> Fn(P::Values<'v>, &'v Invocation) -> Condition<'v>
    + Clone
    + Send
    + Sync
    + 'static,
) {
    node.runs_with(check, input.clone())
        .fork(again, keep, input);
}

#[derive(SystemParam)]
struct ExecuteView<'w, 's> {
    context: VanillaContext<'w, 's>,
    dimension: DimensionView<'w, 's>,
    random: Option<ResMut<'w, LevelRandom>>,
    loot: LootHost<'w, 's>,
    found: Local<'s, SelectionBuffers>,
}

enum Outcome {
    Boolean(bool),
    Count(i32),
}

impl ExecuteView<'_, '_> {
    fn test(&mut self, invocation: &Invocation, test: Test) -> Result<Outcome, CommandFailure> {
        let context = &self.context;
        let state = &invocation.source;
        let source = context.source(state)?;
        let at = |pos: Coordinates| {
            block_floor(pos.position(source.position, source.anchor_position(), source.look))
        };
        match test {
            Test::Entity(entities) => self.found.with(|out| {
                select(context, state, &entities, DeadPlayers::Select, out)?;
                Ok(Outcome::Count(i32::try_from(out.len()).unwrap_or(i32::MAX)))
            }),
            Test::Dimension(id) => {
                let named = dimension(context, id)?;
                Ok(Outcome::Boolean(named.label == state.dimension))
            }
            Test::Loaded(pos) => {
                let [x, _, z] = at(pos);
                Ok(Outcome::Boolean(self.dimension.loaded(x, z)))
            }
            Test::Predicate(value) => {
                let checker = context
                    .lookup()
                    .loot_checker()
                    .ok_or_else(CommandFailure::failed)?;
                let mut loot = LootContext::try_new(ContextKeySet::CommandPredicate)
                    .ok_or_else(CommandFailure::failed)?;
                loot.origin = Some(source.position);
                loot.this_entity = state
                    .mob
                    .map(|mob| mob.entity)
                    .or_else(|| context.targets().players.get(state.player?)?.entity);
                let random = self.random.as_mut().ok_or_else(CommandFailure::failed)?;
                checker
                    .test_predicate(value, &loot, &self.loot.view(None), &mut random.0)
                    .map(Outcome::Boolean)
                    .map_err(|_| CommandFailure::failed())
            }
            Test::Block {
                pos,
                block: predicate,
            } => {
                let pos = at(pos);
                self.dimension.readable(pos)?;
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
}

fn fork_source(
    call: Call<Fork>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut found: Local<SelectionBuffers>,
) -> ModifyResult {
    let Fork { targets, each } = call.input;
    let state = &call.invocation.source;
    let from = context.source(state)?.anchor_position();
    found.with(|out| {
        select(&context, state, &targets, DeadPlayers::Select, out)?;
        for target in out.iter() {
            output.fork(match each {
                Each::As => target.run_as(state),
                Each::At => at_target(context.targets(), state, target),
                Each::PositionedAs => SourceState {
                    position: target.position(),
                    ..*state
                },
                Each::RotatedAs => SourceState {
                    look: target.look(),
                    ..*state
                },
                Each::Facing(anchor) => facing_target(anchor, state, from, target),
            });
        }
        Ok(Modified::Forked)
    })
}

fn change_source(
    call: Call<Change>,
    context: VanillaContext,
    dimension: DimensionView,
) -> ModifyResult {
    let source = context.source(&call.invocation.source)?;
    let state = call.invocation.source.clone();
    let from = source.anchor_position();
    let at = |pos: Coordinates| pos.position(source.position, from, source.look);
    Ok(Modified::One(match call.input {
        Change::Positioned(pos) => SourceState {
            position: at(pos),
            anchor: LookAnchor::Feet,
            ..state
        },
        Change::PositionedOver(heightmap) => positioned_over(&dimension, heightmap, state)?,
        Change::Rotated(rotation) => SourceState {
            look: rotation.resolve(source.look),
            ..state
        },
        Change::Facing(pos) => SourceState {
            look: rotation_toward(from, at(pos)),
            ..state
        },
        Change::Align(axes) => SourceState {
            position: align(axes, state.position),
            ..state
        },
        Change::Anchored(anchor) => SourceState { anchor, ..state },
        Change::In(dimension) => move_to(&context, dimension, state)?,
    }))
}

fn keep(call: Call<Condition>, mut view: ExecuteView) -> ModifyResult {
    let Condition { polarity, test } = call.input;
    let holds = match view.test(call.invocation, test)? {
        Outcome::Boolean(value) => value,
        Outcome::Count(count) => count > 0,
    };
    Ok(if holds == (polarity == Polarity::If) {
        Modified::One(call.invocation.source.clone())
    } else {
        Modified::None
    })
}

fn check(call: Call<Condition>, mut view: ExecuteView, mut output: CommandOutput) -> CommandResult {
    let Condition { polarity, test } = call.input;
    let outcome = view.test(call.invocation, test)?;
    let pass = "commands.execute.conditional.pass";
    let (key, with, result) = match (outcome, polarity) {
        (Outcome::Boolean(true), Polarity::If)
        | (Outcome::Boolean(false) | Outcome::Count(0), Polarity::Unless) => (pass, vec![], 1),
        (Outcome::Count(count), Polarity::If) if count > 0 => (
            "commands.execute.conditional.pass_count",
            vec![count.to_string().into()],
            count,
        ),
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
    output.success(
        call.invocation,
        Text::translate(key, with),
        Feedback::Source,
    );
    Ok(result)
}

fn dimension<'a>(
    context: &'a VanillaContext,
    id: ResourceLocation<'_>,
) -> Result<&'a DimensionEntry, CommandFailure> {
    context.targets().dimensions.named(id).ok_or_else(|| {
        CommandFailure::translate("argument.dimension.invalid", vec![id.to_string().into()])
    })
}

fn move_to(
    context: &VanillaContext,
    id: ResourceLocation<'_>,
    state: SourceState,
) -> Result<SourceState, CommandFailure> {
    let to = dimension(context, id)?;
    let targets = context.targets();
    let from = targets
        .dimensions
        .index_of(state.dimension)
        .and_then(|index| targets.dimensions.get(index))
        .ok_or_else(CommandFailure::failed)?;
    if to.label == from.label {
        return Ok(state);
    }
    let scale = from.coordinate_scale / to.coordinate_scale;
    Ok(SourceState {
        dimension: to.label,
        position: DVec3::new(
            state.position.x * scale,
            state.position.y,
            state.position.z * scale,
        ),
        ..state
    })
}

fn positioned_over(
    dimension: &DimensionView,
    heightmap: HeightmapName,
    state: SourceState,
) -> Result<SourceState, CommandFailure> {
    let [x, _, z] = block_floor(state.position);
    if !dimension.loaded(x, z) {
        return Err(unloaded());
    }
    let height = dimension.height(heightmap, x, z).ok_or_else(unloaded)?;
    Ok(SourceState {
        position: DVec3::new(state.position.x, f64::from(height), state.position.z),
        ..state
    })
}

fn at_target(targets: &CommandTargets, state: &SourceState, target: EntityView<'_>) -> SourceState {
    SourceState {
        dimension: target.dimension_label(targets, state.dimension),
        position: target.position(),
        look: target.look(),
        ..*state
    }
}

fn facing_target(
    anchor: LookAnchor,
    state: &SourceState,
    from: DVec3,
    target: EntityView<'_>,
) -> SourceState {
    let to = mcrs_minecraft_command::anchored(anchor, target.position(), target.eye_height());
    SourceState {
        look: rotation_toward(from, to),
        ..*state
    }
}
