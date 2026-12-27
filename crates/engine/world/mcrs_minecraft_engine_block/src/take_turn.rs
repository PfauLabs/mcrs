use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::Query;
use bevy_ecs::system::{In, Res, ResMut};
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, WorldKinds};
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockDrops};
use mcrs_minecraft_engine_body_query::LiveBodies;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_simulation::CellWrite;
use mcrs_minecraft_volume::BlockVolume;
use smallvec::SmallVec;

use crate::block_break::plan_break;
use crate::block_step::{BlockStep, DropRolls, Moment};
use crate::block_turn::{
    BlockBreak, BlockTurn, BrokenBlocks, NotRun, TurnError, TurnReport, TurnResult,
};
use crate::cell_volume::CellVolume;
use crate::dig_rate::harvests;

pub(crate) fn take_turn<B, D>(
    In(turn): In<BlockTurn>,
    players: Query<&Owner>,
    time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut broken_blocks: ResMut<BrokenBlocks>,
    bodies: LiveBodies,
    step: BlockStep<B, D>,
) -> TurnResult
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    let BlockStep {
        mut blocks,
        dims,
        block_entities,
        streams,
        mut kernel,
        rolls,
        mut outlets,
        mut scratch,
    } = step;
    let (dimension, _, simulation) =
        (dims.single()).map_err(|_| TurnError::NotRun(NotRun::NoDimension))?;
    let view = blocks
        .get_mut(dimension)
        .ok_or(TurnError::NotRun(NotRun::NoDimension))?;
    let moment = kernel.turn(time.0);
    let mut broken = None;
    let mut parts = SmallVec::new();
    if let BlockTurn::Break(hit) = &turn {
        let &Owner(breaker) =
            (players.get(hit.player)).map_err(|_| TurnError::NotRun(NotRun::PlayerLeft))?;
        let definitions = kernel.definitions();
        let changes = &mut outlets.changes;
        parts = plan_break(hit, breaker, &view, definitions, &mut packets, changes)
            .map_err(TurnError::Refused)?;
        broken = roll_break(
            hit,
            &parts,
            &view,
            definitions,
            &rolls,
            moment,
            &mut outlets.stacks,
        );
    }

    let mut stepper = kernel.stepper(CellVolume { view, simulation }, &mut scratch.out);
    match &turn {
        BlockTurn::Break(_) => stepper.write(moment.now, &parts),
        BlockTurn::Place(write) => stepper.place(moment.now, write, &bodies),
        BlockTurn::Write(cells) => stepper.write(moment.now, cells),
    }
    outlets.marks.mark_writes(&stepper.out.writes);
    let streams = streams.get(dimension).ok();
    let report = stepper.hand_off(moment, &block_entities, streams, &rolls, &mut outlets);
    let changed = report.changed_writes;
    if changed > 0 {
        broken_blocks.extend(broken);
    } else if let Some(refusal) = report.first_refusal {
        return Err(TurnError::Refused(refusal));
    }
    Ok(TurnReport { changed })
}

fn roll_break<D: BlockDrops + Send + Sync + 'static>(
    hit: &BlockBreak,
    cells: &[CellWrite],
    view: &impl BlockVolume,
    definitions: &BlockDefinitions,
    rolls: &DropRolls<D>,
    moment: Moment,
    stacks: &mut Vec<ItemStack>,
) -> Option<BlockBroken> {
    let left = cells.iter().find(|cell| cell.pos == hit.pos)?.state;
    let state = view.block(hit.pos).ok()?;
    let mut drops = Vec::new();
    if hit.drops {
        let part = cells.iter().find(|cell| cell.pos != hit.pos);
        if let Some(pos) = part.map(|cell| cell.pos)
            && let Ok(other) = view.block(pos)
        {
            let block = rolls.dropping(pos, other, None, moment);
            let after_hit = |at| {
                if at == hit.pos {
                    Some(left)
                } else {
                    view.block(at).ok()
                }
            };
            drops.extend(rolls.roll(&block, after_hit, stacks));
        }
        if harvests(definitions, state) {
            let block = rolls.dropping(hit.pos, state, Some(hit.player), moment);
            drops.extend(rolls.roll(&block, |at| view.block(at).ok(), stacks));
        }
    }
    Some(BlockBroken {
        at: hit.pos,
        state,
        breaker: hit.player,
        drops,
    })
}
