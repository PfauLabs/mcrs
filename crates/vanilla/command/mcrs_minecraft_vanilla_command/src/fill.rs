use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_block::block_schema::PropertySet;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_behaviour::{WriteIdRange, WriteResult};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::BlockStateArgument;
use mcrs_minecraft_command_context::{CommandContext, CommandFailure, CommandResult, Invocation};
use mcrs_minecraft_command_coordinate::{BlockPosArgument, Coordinates, block_floor};
use mcrs_minecraft_command_effects::{Call, CommandAnswer, CommandRegistrar, Feedback};
use mcrs_minecraft_engine_block::BlockSimulationSet;
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_block_update::{BlockWriteOutcome, WriteAnswerSet, WriteIds};
use mcrs_minecraft_engine_channel::{CommandHandoff, DimMail};
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::{DimensionLabel, GameRules};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::DimensionView;
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

use crate::forceload::ForcedColumns;

const COMMAND_SET: BlockUpdateFlags =
    BlockUpdateFlags::CLIENTS.union(BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDEEFFECTS);
const COMMAND_STRICT: BlockUpdateFlags = COMMAND_SET
    .union(BlockUpdateFlags::KNOWN_SHAPE)
    .union(BlockUpdateFlags::SUPPRESS_DROPS)
    .union(BlockUpdateFlags::SKIP_ON_PLACE);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Plain,
    Outline,
    Hollow,
    Strict,
}

#[derive(Clone, Copy)]
pub(crate) struct FillCommand {
    from: ArgumentHandle<BlockPosArgument>,
    to: ArgumentHandle<BlockPosArgument>,
    block: ArgumentHandle<BlockStateArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Mode>,
) -> Result<FillCommand, BuildError> {
    let fill = registrar
        .literal(NodeId::ROOT, "fill")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let from = registrar.arg(fill, "from", BlockPosArgument).id()?;
    let to = registrar.arg(from.node(), "to", BlockPosArgument).id()?;
    let block = registrar
        .arg(to.node(), "block", BlockStateArgument)
        .runs(Mode::Plain)
        .id()?;
    for (name, mode) in [
        ("outline", Mode::Outline),
        ("hollow", Mode::Hollow),
        ("replace", Mode::Plain),
        ("strict", Mode::Strict),
    ] {
        let _ = registrar.literal(block.node(), name).runs(mode).id()?;
    }
    Ok(FillCommand { from, to, block })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Region {
    min: BlockPos,
    max: BlockPos,
}

impl Region {
    pub(crate) fn new(a: BlockPos, b: BlockPos) -> Self {
        Self {
            min: BlockPos::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            max: BlockPos::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        }
    }

    pub(crate) fn volume(self) -> i64 {
        let side = |min: i32, max: i32| i64::from(max) - i64::from(min) + 1;
        side(self.min.x, self.max.x)
            .saturating_mul(side(self.min.y, self.max.y))
            .saturating_mul(side(self.min.z, self.max.z))
    }

    pub(crate) fn check(self, limit: i32) -> Result<(), CommandFailure> {
        let volume = self.volume();
        if volume > i64::from(limit) {
            return Err(CommandFailure::translate(
                "commands.fill.toobig",
                vec![limit.into(), volume.into()],
            ));
        }
        Ok(())
    }

    fn is_border(self, pos: BlockPos) -> bool {
        pos.x == self.min.x
            || pos.x == self.max.x
            || pos.y == self.min.y
            || pos.y == self.max.y
            || pos.z == self.min.z
            || pos.z == self.max.z
    }

    fn positions(self) -> impl Iterator<Item = BlockPos> {
        (self.min.z..=self.max.z).flat_map(move |z| {
            (self.min.y..=self.max.y)
                .flat_map(move |y| (self.min.x..=self.max.x).map(move |x| BlockPos::new(x, y, z)))
        })
    }

    pub(crate) fn target(
        self,
        mode: Mode,
        pos: BlockPos,
        block: BlockStateId,
    ) -> Option<BlockStateId> {
        match mode {
            Mode::Plain | Mode::Strict => Some(block),
            _ if self.is_border(pos) => Some(block),
            Mode::Outline => None,
            Mode::Hollow => Some(BlockStateId::AIR),
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct FillWorld<'w, 's> {
    view: DimensionView<'w, 's>,
    rules: Option<Res<'w, GameRules>>,
    blocks: Option<Res<'w, Blocks>>,
    forced: Res<'w, ForcedColumns>,
    label: Res<'w, DimensionLabel>,
}

pub(crate) fn run(
    In(call): In<Call<Mode, FillCommand>>,
    context: VanillaContext,
    world: FillWorld,
    mut commands: Commands,
    mut sets: MessageWriter<BlockSetRequest>,
    mut ids: ResMut<WriteIds>,
    mut pending: ResMut<PendingFills>,
) -> CommandResult {
    let FillWorld {
        view,
        rules,
        blocks,
        forced,
        label,
    } = world;
    let command = call.command;
    let source = context.source(&call.invocation.source)?;
    let corner = |handle: ArgumentHandle<BlockPosArgument>| -> Result<BlockPos, CommandFailure> {
        let coordinates: Coordinates = context.arg(&call.invocation, handle)?;
        let [x, y, z] = block_floor(coordinates.position(
            source.position,
            source.anchor_position(),
            source.look(),
        ));
        Ok(BlockPos::new(x, y, z))
    };
    let (from, to) = (corner(command.from)?, corner(command.to)?);
    let landing =
        |pos: BlockPos| !view.loaded(pos.x, pos.z) && forced.contains(ColumnPos::from(pos));
    if landing(from) || landing(to) {
        run_next_tick(commands.reborrow(), &context, &label, &call.invocation);
        return Ok(0);
    }
    view.readable([from.x, from.y, from.z])?;
    view.readable([to.x, to.y, to.z])?;
    let region = Region::new(from, to);
    let limit = rules.as_deref().map_or_else(
        || GameRules::default().get(GameRule::MaxBlockModifications),
        |rules| rules.get(GameRule::MaxBlockModifications),
    );
    region.check(limit)?;
    let block = context.arg(&call.invocation, command.block)?;
    let state = blocks
        .as_deref()
        .and_then(|blocks| block.state(blocks))
        .ok_or_else(CommandFailure::failed)?;
    let listed = block
        .listed(blocks.as_deref().ok_or_else(CommandFailure::failed)?)
        .ok_or_else(CommandFailure::failed)?;
    let dimension = view.dimension().ok_or_else(CommandFailure::failed)?;
    let strict = call.branch == Mode::Strict;
    let flags = if strict { COMMAND_STRICT } else { COMMAND_SET };
    let mut first = None;
    let mut len: u32 = 0;
    for pos in region.positions() {
        let Some(target) = region.target(call.branch, pos, state) else {
            continue;
        };
        let id = ids.allocate();
        first.get_or_insert(id);
        len = len.saturating_add(1);
        let request = if strict {
            BlockSetRequest::set(dimension, pos, target)
        } else if target == state {
            BlockSetRequest::adapt(dimension, pos, target, listed)
        } else {
            BlockSetRequest::adapt(dimension, pos, target, PropertySet::EMPTY)
        };
        sets.write(BlockSetRequest {
            id: Some(id),
            flags,
            recursion_left: BlockSetRequest::RECURSION_LIMIT,
            ..request
        });
    }
    let first = first.ok_or_else(CommandFailure::failed)?;
    if !strict {
        sets.write(BlockSetRequest::follow_up(
            dimension,
            region.min,
            ids.allocate(),
            WriteIdRange::new(first, len),
        ));
    }
    pending.0.push(PendingFill {
        invocation: call.invocation,
        ids: WriteIdRange::new(first, len),
        changed: 0,
    });
    Ok(0)
}

#[derive(Resource, Default)]
pub(crate) struct PendingFills(Vec<PendingFill>);

struct PendingFill {
    invocation: Invocation,
    ids: WriteIdRange,
    changed: i32,
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn fills_pending(pending: Res<PendingFills>) -> bool {
    !pending.0.is_empty()
}

pub(crate) fn answer(
    mut outcomes: MessageReader<BlockWriteOutcome>,
    mut pending: ResMut<PendingFills>,
    mut reply: CommandAnswer,
) {
    for outcome in outcomes.read() {
        if !matches!(outcome.result, WriteResult::Written { changed: true, .. }) {
            continue;
        }
        if let Some(fill) = pending
            .0
            .iter_mut()
            .find(|fill| fill.ids.contains(outcome.id))
        {
            fill.changed = fill.changed.saturating_add(1);
        }
    }
    for fill in pending.0.drain(..) {
        if fill.changed == 0 {
            reply.fail(
                &fill.invocation,
                CommandFailure::translate("commands.fill.failed", vec![]),
            );
            continue;
        }
        reply.success(
            &fill.invocation,
            Text::translate_args("commands.fill.success", vec![fill.changed.into()]),
            Feedback::SourceAndOperators,
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FillAnswerPlugin;

impl Plugin for FillAnswerPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<BlockWriteOutcome>()
            .init_resource::<WriteIds>()
            .init_resource::<PendingFills>()
            .add_systems(
                FixedUpdate,
                answer
                    .run_if(fills_pending)
                    .in_set(TickSet::WorldWrite)
                    .in_set(WriteAnswerSet::Fill)
                    .after(BlockSimulationSet)
                    .before(DamageSet::Collect),
            );
    }
}

pub(crate) fn run_next_tick(
    mut commands: Commands<'_, '_>,
    context: &CommandContext<VanillaCommands>,
    label: &DimensionLabel,
    invocation: &Invocation,
) {
    let handoff = CommandHandoff::single(
        label.0,
        invocation.output,
        context.line().to_owned(),
        invocation.source.clone(),
        invocation.stage(),
    );
    commands.queue(move |world: &mut World| {
        world.get_resource_or_init::<DimMail>().hand_off(handoff);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_over_the_limit_is_too_big_and_one_at_the_limit_is_not() {
        let region = Region::new(BlockPos::new(181, -61, 181), BlockPos::new(0, -61, 0));
        assert_eq!(region.volume(), 33124);
        assert_eq!(
            region.check(32768),
            Err(CommandFailure::translate(
                "commands.fill.toobig",
                vec![32768.into(), 33124i64.into()]
            ))
        );
        assert_eq!(region.check(33124), Ok(()));
    }

    #[test]
    fn hollow_clears_the_inner_positions_and_a_flat_region_has_none() {
        let block = BlockStateId::checked(5, 10).expect("below the bound");
        let cube = Region::new(BlockPos::new(0, 0, 0), BlockPos::new(2, 2, 2));
        let centre = BlockPos::new(1, 1, 1);
        assert_eq!(
            cube.target(Mode::Hollow, centre, block),
            Some(BlockStateId::AIR)
        );
        assert_eq!(cube.target(Mode::Outline, centre, block), None);
        let ring = Region::new(BlockPos::new(0, -60, 0), BlockPos::new(4, -60, 4));
        let inner = BlockPos::new(2, -60, 2);
        assert_eq!(ring.target(Mode::Hollow, inner, block), Some(block));
        assert_eq!(ring.positions().count(), 25);
    }
}
