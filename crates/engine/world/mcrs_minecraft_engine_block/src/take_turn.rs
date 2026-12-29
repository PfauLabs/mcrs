use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::Query;
use bevy_ecs::system::{In, Res, ResMut};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, WorldKinds};
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockDrops, BlockDropsRolled};
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket};
use mcrs_minecraft_engine_entity_query::NearbyEntities;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_simulation::Broken;

use crate::block_break::send_break_events;
use crate::block_step::{BlockStep, DropRolls, Moment, StepScratch, Stepper};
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
    entities: NearbyEntities,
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
    let StepScratch { out, drops, .. } = &mut *scratch;
    let mut stepper = kernel.stepper(CellVolume { view, simulation }, out);
    let mut rolled = [None, None];
    match &turn {
        BlockTurn::Break(hit) => {
            let breaker = (hit.breaker)
                .map(|player| players.get(player).map(|&Owner(session)| session))
                .transpose()
                .map_err(|_| TurnError::NotRun(NotRun::PlayerLeft))?;
            stepper.break_block(moment.now, hit);
            if let Some(broken) = &stepper.out.broken {
                send_break_events(broken, breaker, &mut packets, &mut outlets.changes);
                if stepper.out.report.changed_writes > 0 {
                    rolled = roll_break(hit, broken, &stepper, &rolls, moment, drops);
                    broken_blocks.push(BlockBroken {
                        at: hit.pos,
                        state: broken.hit.state,
                        breaker: hit.breaker,
                    });
                }
            }
        }
        BlockTurn::Place(write) => stepper.place(moment.now, write, &entities),
        BlockTurn::Write(cells) => stepper.write(moment.now, cells),
    }
    outlets.marks.mark_writes(&stepper.out.writes);
    let streams = streams.get(dimension).ok();
    let report = stepper.hand_off(
        moment,
        &block_entities,
        streams,
        &rolls,
        &mut outlets,
        drops,
    );
    outlets.dropped.write_batch(rolled.into_iter().flatten());
    let changed = report.changed_writes;
    match report.first_refusal {
        Some(refusal) if changed == 0 => Err(TurnError::Refused(refusal)),
        _ => Ok(TurnReport { changed }),
    }
}

fn roll_break<B, D>(
    hit: &BlockBreak,
    broken: &Broken,
    stepper: &Stepper<B>,
    rolls: &DropRolls<D>,
    moment: Moment,
    drops: &mut Vec<ItemStack>,
) -> [Option<BlockDropsRolled>; 2]
where
    B: BlockBehaviour<WorldKinds>,
    D: BlockDrops + Send + Sync + 'static,
{
    if !hit.drops {
        return [None, None];
    }
    let of_other = broken.other.and_then(|other| {
        let block = rolls.dropping(other.pos, other.state, None, moment);
        let after_hit = |at| {
            if at == broken.hit.pos {
                Some(broken.hit.left)
            } else {
                stepper.block_before(at)
            }
        };
        let rolled = rolls.roll(&block, after_hit, drops)?;
        Some(BlockDropsRolled {
            breaker: hit.breaker,
            ..rolled
        })
    });
    let of_hit = (hit.breaker.is_none() || harvests(stepper.definitions, broken.hit.state))
        .then(|| rolls.dropping(hit.pos, broken.hit.state, hit.breaker, moment))
        .and_then(|block| rolls.roll(&block, |at| stepper.block_before(at), drops));
    [of_other, of_hit]
}
