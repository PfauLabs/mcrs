use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::Query;
use bevy_ecs::system::{In, Res, ResMut};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, WorldKinds};
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockDrops};
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket};
use mcrs_minecraft_engine_entity_query::NearbyEntities;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_simulation::Broken;

use crate::block_break::send_break_events;
use crate::block_step::{BlockStep, DropRolls, Moment, Stepper};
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
    let mut stepper = kernel.stepper(CellVolume { view, simulation }, &mut scratch.out);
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
                    let stacks = &mut *outlets.stacks;
                    broken_blocks.push(roll_break(hit, broken, &stepper, &rolls, moment, stacks));
                }
            }
        }
        BlockTurn::Place(write) => stepper.place(moment.now, write, &entities),
        BlockTurn::Write(cells) => stepper.write(moment.now, cells),
    }
    outlets.marks.mark_writes(&stepper.out.writes);
    let streams = streams.get(dimension).ok();
    let report = stepper.hand_off(moment, &block_entities, streams, &rolls, &mut outlets);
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
    stacks: &mut Vec<ItemStack>,
) -> BlockBroken
where
    B: BlockBehaviour<WorldKinds>,
    D: BlockDrops + Send + Sync + 'static,
{
    let mut drops = Vec::new();
    if hit.drops {
        if let Some(other) = broken.other {
            let block = rolls.dropping(other.pos, other.state, None, moment);
            let after_hit = |at| {
                if at == broken.hit.pos {
                    Some(broken.hit.left)
                } else {
                    stepper.block_before(at)
                }
            };
            drops.extend(rolls.roll(&block, after_hit, stacks));
        }
        if hit.breaker.is_none() || harvests(stepper.definitions, broken.hit.state) {
            let block = rolls.dropping(hit.pos, broken.hit.state, hit.breaker, moment);
            drops.extend(rolls.roll(&block, |at| stepper.block_before(at), stacks));
        }
    }
    BlockBroken {
        at: hit.pos,
        state: broken.hit.state,
        breaker: hit.breaker,
        drops,
    }
}
