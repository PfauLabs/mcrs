use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_support::BlockSupport;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::BlockStateArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{BlockPosArgument, Coordinates, block_floor};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, Feedback};
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{DimensionView, VanillaCommands, VanillaContext};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

use crate::fill::run_next_tick;
use crate::forceload::ForcedColumns;

const COMMAND_SET: BlockUpdateFlags =
    BlockUpdateFlags::CLIENTS.union(BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDEEFFECTS);
const STRICT_SET: BlockUpdateFlags = COMMAND_SET
    .union(BlockUpdateFlags::KNOWN_SHAPE)
    .union(BlockUpdateFlags::SKIP_ON_PLACE);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Replace,
    Keep,
    Strict,
}

#[derive(Clone, Copy)]
pub(crate) struct SetBlockCommand {
    pos: ArgumentHandle<BlockPosArgument>,
    block: ArgumentHandle<BlockStateArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Mode>,
) -> Result<SetBlockCommand, BuildError> {
    let setblock = registrar
        .literal(NodeId::ROOT, "setblock")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let pos = registrar.arg(setblock, "pos", BlockPosArgument).id()?;
    let block = registrar
        .arg(pos.node(), "block", BlockStateArgument)
        .runs(Mode::Replace)
        .id()?;
    for (name, mode) in [
        ("replace", Mode::Replace),
        ("keep", Mode::Keep),
        ("strict", Mode::Strict),
    ] {
        let _ = registrar.literal(block.node(), name).runs(mode).id()?;
    }
    Ok(SetBlockCommand { pos, block })
}

#[derive(SystemParam)]
pub(crate) struct SetBlockWorld<'w, 's> {
    view: DimensionView<'w, 's>,
    blocks: Option<Res<'w, Blocks>>,
    support: Option<Res<'w, BlockSupport>>,
    forced: Res<'w, ForcedColumns>,
    label: Res<'w, DimensionLabel>,
}

pub(crate) fn run(
    In(call): In<Call<Mode, SetBlockCommand>>,
    context: VanillaContext,
    world: SetBlockWorld,
    mut commands: Commands,
    mut output: CommandOutput,
    mut sets: MessageWriter<BlockSetRequest>,
) -> CommandResult {
    let SetBlockWorld {
        view,
        blocks,
        support,
        forced,
        label,
    } = world;
    let source = context.source(&call.invocation.source)?;
    let coordinates: Coordinates = context.arg(&call.invocation, call.command.pos)?;
    let [x, y, z] =
        block_floor(coordinates.position(source.position, source.anchor_position(), source.look()));
    let pos = BlockPos::new(x, y, z);
    if !view.loaded(pos.x, pos.z) && forced.contains(ColumnPos::from(pos)) {
        run_next_tick(commands.reborrow(), &context, &label, &call.invocation);
        return Ok(0);
    }
    view.readable([pos.x, pos.y, pos.z])?;
    let current = view.block_state([pos.x, pos.y, pos.z]);
    if call.branch == Mode::Keep && current != Some(BlockStateId::AIR) {
        return Err(CommandFailure::translate(
            "commands.setblock.failed",
            vec![],
        ));
    }
    let block = context.arg(&call.invocation, call.command.block)?;
    let blocks = blocks.as_deref().ok_or_else(CommandFailure::failed)?;
    let raw = block.state(blocks).ok_or_else(CommandFailure::failed)?;
    let target = if call.branch != Mode::Strict
        && let Some(support) = support.as_deref()
    {
        let connected = support.connect_state(raw, pos, |neighbour| {
            view.block_state([neighbour.x, neighbour.y, neighbour.z])
                .unwrap_or(BlockStateId::AIR)
        });
        block
            .overwrite_defined(blocks, connected)
            .unwrap_or(connected)
    } else {
        raw
    };
    if current == Some(target) {
        return Err(CommandFailure::translate(
            "commands.setblock.failed",
            vec![],
        ));
    }
    let dimension = view.dimension().ok_or_else(CommandFailure::failed)?;
    sets.write(BlockSetRequest {
        dimension,
        pos,
        new_state: target,
        flags: if call.branch == Mode::Strict {
            STRICT_SET
        } else {
            COMMAND_SET
        },
        recursion_left: BlockSetRequest::RECURSION_LIMIT,
    });
    output.success(
        &call.invocation,
        Text::translate_args(
            "commands.setblock.success",
            vec![pos.x.into(), pos.y.into(), pos.z.into()],
        ),
        Feedback::SourceAndOperators,
    );
    Ok(1)
}
