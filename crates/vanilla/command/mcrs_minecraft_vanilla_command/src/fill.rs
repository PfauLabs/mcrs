use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::BlockStateArgument;
use mcrs_minecraft_command_context::{CommandContext, CommandFailure, CommandResult, Invocation};
use mcrs_minecraft_command_coordinate::{BlockPosArgument, Coordinates, block_floor};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, Feedback};
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_channel::{CommandHandoff, DimMail};
use mcrs_minecraft_engine_dimension::{DimensionLabel, GameRules};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::DimensionView;
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

use crate::forceload::ForcedColumns;

const COMMAND_SET: BlockUpdateFlags =
    BlockUpdateFlags::CLIENTS.union(BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDEEFFECTS);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Plain,
    Outline,
    Hollow,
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

    fn contains(self, pos: BlockPos) -> bool {
        (self.min.x..=self.max.x).contains(&pos.x)
            && (self.min.y..=self.max.y).contains(&pos.y)
            && (self.min.z..=self.max.z).contains(&pos.z)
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
            Mode::Plain => Some(block),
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
    support: Option<Res<'w, BlockSupport>>,
    forced: Res<'w, ForcedColumns>,
    label: Res<'w, DimensionLabel>,
}

pub(crate) fn run(
    In(call): In<Call<Mode, FillCommand>>,
    context: VanillaContext,
    world: FillWorld,
    mut commands: Commands,
    mut output: CommandOutput,
    mut sets: MessageWriter<BlockSetRequest>,
) -> CommandResult {
    let FillWorld {
        view,
        rules,
        blocks,
        support,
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
    let blocks = blocks.as_deref().ok_or_else(CommandFailure::failed)?;
    let state = block.state(blocks).ok_or_else(CommandFailure::failed)?;
    let dimension = view.dimension().ok_or_else(CommandFailure::failed)?;
    let mut changed: i32 = 0;
    for pos in region.positions() {
        let Some(raw_target) = region.target(call.branch, pos, state) else {
            continue;
        };
        let target = if raw_target == state
            && let Some(support) = support.as_deref()
        {
            let connected = support.connect_state(raw_target, pos, |neighbour| {
                if region.contains(neighbour)
                    && let Some(planned) = region.target(call.branch, neighbour, state)
                {
                    return planned;
                }
                view.block_state([neighbour.x, neighbour.y, neighbour.z])
                    .unwrap_or(BlockStateId::AIR)
            });
            block
                .overwrite_defined(blocks, connected)
                .unwrap_or(connected)
        } else {
            raw_target
        };
        if view.block_state([pos.x, pos.y, pos.z]) == Some(target) {
            continue;
        }
        sets.write(BlockSetRequest {
            dimension,
            pos,
            new_state: target,
            flags: COMMAND_SET,
            recursion_left: BlockSetRequest::RECURSION_LIMIT,
        });
        changed = changed.saturating_add(1);
    }
    if changed == 0 {
        return Err(CommandFailure::translate("commands.fill.failed", vec![]));
    }
    output.success(
        &call.invocation,
        Text::translate_args("commands.fill.success", vec![changed.into()]),
        Feedback::SourceAndOperators,
    );
    Ok(changed)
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
