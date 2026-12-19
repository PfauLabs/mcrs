use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::IntegerArgument;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::{
    EntityArgument, ItemPredicate, ItemPredicateArgument,
};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_engine_item_commit::{InventoryRequests, RequestCommandsExt};
use mcrs_minecraft_engine_item_request::{Request, RequestId, RequestPurpose};
use mcrs_minecraft_engine_slots::{SlotRef, Slots};
use mcrs_minecraft_inventory_transaction::Op;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_text::{Text, TranslateArg};

use crate::{
    DeadPlayers, SelectionBuffers, SelfSource, VanillaCommands, VanillaContext, targets_or_self,
};

#[derive(Clone, Debug)]
pub struct ClearStacks {
    pub player: Entity,
    pub ops: Vec<Op<SlotRef, Entity>>,
}

#[derive(Clone, Copy)]
pub struct ClearCommand {
    targets: ArgumentHandle<EntityArgument>,
    item: ArgumentHandle<ItemPredicateArgument>,
    limit: ArgumentHandle<IntegerArgument>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Removal {
    Query,
    All,
    Limit(i32),
}

pub fn build_clear(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<ClearCommand, BuildError> {
    let clear = registrar
        .literal(NodeId::ROOT, "clear")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .runs(())
        .in_any_world()
        .id()?;
    let targets = registrar
        .arg(clear, "targets", EntityArgument::PLAYERS)
        .runs(())
        .in_any_world()
        .id()?;
    let item = registrar
        .arg(targets.node(), "item", ItemPredicateArgument)
        .runs(())
        .in_any_world()
        .id()?;
    let limit = registrar
        .arg(
            item.node(),
            "maxCount",
            IntegerArgument {
                min: 0,
                max: IntegerArgument::ANY.max,
            },
        )
        .runs(())
        .in_any_world()
        .id()?;
    Ok(ClearCommand {
        targets,
        item,
        limit,
    })
}

pub fn run_clear(
    In(call): In<Call<(), ClearCommand>>,
    context: VanillaContext,
    players: Query<(&Slots, &PlayerHolders)>,
    holders: Query<&Slots>,
    stacks: Query<(&Kind, &Count)>,
    mut output: CommandOutput,
    mut clears: ResMut<EffectQueue<ClearStacks>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let command = call.command;
    found.with(|targets| {
        targets_or_self(
            &context,
            &call.invocation,
            command.targets,
            "argument.entity.notfound.player",
            SelfSource::Player,
            DeadPlayers::Select,
            targets,
        )?;
        let predicate = context
            .opt(&call.invocation, command.item)?
            .unwrap_or(ItemPredicate::Any);
        let removal = match context.opt(&call.invocation, command.limit)? {
            None => Removal::All,
            Some(0) => Removal::Query,
            Some(limit) => Removal::Limit(limit),
        };
        if targets.players().any(|target| target.entity.is_none()) {
            return Err(CommandFailure::failed());
        }
        let mut total: i32 = 0;
        let mut reached = 0_i32;
        let mut last = None;
        let mut searched = 0_i32;
        for target in targets.players() {
            searched = searched.saturating_add(1);
            let entity = target.entity.ok_or_else(CommandFailure::failed)?;
            let (inventory, held) = players.get(entity).map_err(|_| CommandFailure::failed())?;
            let order = [
                (entity, Some(inventory)),
                (held.craft_grid, holders.get(held.craft_grid).ok()),
                (held.cursor, holders.get(held.cursor).ok()),
            ];
            let (value, ops) = scan(order, &stacks, &predicate, removal);
            if !ops.is_empty() {
                output.effect(
                    &mut clears,
                    ClearStacks {
                        player: entity,
                        ops,
                    },
                );
            }
            total = total.saturating_add(value);
            if value > 0 {
                reached = reached.saturating_add(1);
                last = Some(target);
            }
        }
        if total == 0 {
            let only = targets.players().next().filter(|_| searched == 1);
            return Err(match only {
                Some(target) => CommandFailure::translate(
                    "clear.failed.single",
                    vec![TranslateArg::Text(target.display_name())],
                ),
                None => CommandFailure::translate("clear.failed.multiple", vec![searched.into()]),
            });
        }
        let (single, multiple) = if removal == Removal::Query {
            ("commands.clear.test.single", "commands.clear.test.multiple")
        } else {
            (
                "commands.clear.success.single",
                "commands.clear.success.multiple",
            )
        };
        let message = match last.filter(|_| reached == 1) {
            Some(target) => Text::translate_args(
                single,
                vec![total.into(), TranslateArg::Text(target.display_name())],
            ),
            None => Text::translate_args(multiple, vec![total.into(), reached.into()]),
        };
        output.success(&call.invocation, message, Feedback::SourceAndOperators);
        Ok(total)
    })
}

fn scan(
    order: [(Entity, Option<&Slots>); 3],
    stacks: &Query<(&Kind, &Count)>,
    predicate: &ItemPredicate,
    removal: Removal,
) -> (i32, Vec<Op<SlotRef, Entity>>) {
    let mut value: i32 = 0;
    let mut ops = Vec::new();
    for (holder, slots) in order {
        for (index, stack) in slots.into_iter().flat_map(Slots::iter).enumerate() {
            let (Some(stack), Ok(index)) = (stack, u16::try_from(index)) else {
                continue;
            };
            let Ok((kind, count)) = stacks.get(stack) else {
                continue;
            };
            if !predicate.test(*kind) {
                continue;
            }
            let count = count.get();
            let removed = match removal {
                Removal::Query => {
                    value = value.saturating_add(i32::from(count));
                    continue;
                }
                Removal::All => count,
                Removal::Limit(limit) => {
                    let room = limit.saturating_sub(value).max(0);
                    u8::try_from(room).map_or(count, |room| room.min(count))
                }
            };
            if removed == 0 {
                continue;
            }
            value = value.saturating_add(i32::from(removed));
            let left = count.saturating_sub(removed);
            ops.push(Op::Set {
                slot: SlotRef { holder, index },
                stack: (left > 0).then_some(stack),
                count: left,
            });
        }
    }
    (value, ops)
}

pub fn apply_clear(worlds: &mut Worlds, ClearStacks { player, ops }: ClearStacks) {
    let world = worlds.world_mut();
    let Some(source) = world
        .get_resource::<InventoryRequests>()
        .map(|requests| requests.source)
    else {
        tracing::error!(
            ?player,
            "a clear did not apply: no inventory takes requests"
        );
        return;
    };
    let id = RequestId {
        source,
        serial: RequestPurpose::Clear.serial(),
    };
    let request = ops.into_iter().fold(Request::new(id), Request::with);
    world.commands().entity(player).request(request);
    world.flush();
}
