use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::IntegerArgument;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, ItemInput, ItemStackArgument};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_engine_player_flow::GiveOrder;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_item_shape::{Holds, NameLookup, NameTable};
use mcrs_minecraft_item_stack::{Count, ItemStack, MaxStackSize};
use mcrs_minecraft_item_stack_saved::write_saved;
use mcrs_minecraft_item_table::{ItemTable, StackWithTable, validate_strict};
use mcrs_minecraft_item_tooltip::{bracketed_name, item_name};
use mcrs_minecraft_text::{HoverEvent, IntoText, ItemHover, Text, TranslateArg};

use crate::targets_or_self;
use crate::{DeadPlayers, SelectionBuffers, SelfSource, VanillaCommands, VanillaContext};

const PARTS_PER_TARGET: i32 = 100;

#[derive(Clone, Debug)]
pub struct GiveItems {
    pub player: PlayerSession,
    pub order: GiveOrder,
}

#[derive(Clone, Copy)]
pub struct GiveCommand {
    targets: ArgumentHandle<EntityArgument>,
    item: ArgumentHandle<ItemStackArgument>,
    count: ArgumentHandle<IntegerArgument>,
}

pub fn build_give(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<GiveCommand, BuildError> {
    let give = registrar
        .literal(NodeId::ROOT, "give")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let targets = registrar
        .arg(give, "targets", EntityArgument::PLAYERS)
        .id()?;
    let item = registrar
        .arg(targets.node(), "item", ItemStackArgument)
        .runs(())
        .in_any_world()
        .id()?;
    let count = registrar
        .arg(
            item.node(),
            "count",
            IntegerArgument {
                min: 1,
                max: IntegerArgument::ANY.max,
            },
        )
        .runs(())
        .in_any_world()
        .id()?;
    Ok(GiveCommand {
        targets,
        item,
        count,
    })
}

pub fn run_give(
    In(call): In<Call<(), GiveCommand>>,
    context: VanillaContext,
    items: Option<Res<ItemTable>>,
    mut output: CommandOutput,
    mut gives: ResMut<EffectQueue<GiveItems>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let command = call.command;
    let input = context.arg(&call.invocation, command.item)?;
    let count = context.opt(&call.invocation, command.count)?.unwrap_or(1);
    let items: &ItemTable = items.as_deref().ok_or_else(CommandFailure::failed)?;
    found.with(|targets| {
        targets_or_self(
            &context,
            &call.invocation,
            command.targets,
            "argument.entity.notfound.player",
            SelfSource::Player,
            DeadPlayers::Skip,
            targets,
        )?;
        let size = match input.stack() {
            Some(stack) => {
                let view = StackWithTable::new(stack, items);
                validate_strict(&view).map_err(|error| {
                    CommandFailure::translate(
                        "arguments.item.malformed",
                        vec![error.to_string().into()],
                    )
                })?;
                MaxStackSize::capacity(Holds::get(&view))
            }
            None => 1,
        };
        let text = item_text(&input, items)?;
        let limit = i32::from(size).saturating_mul(PARTS_PER_TARGET);
        if count > limit {
            return Err(CommandFailure::translate(
                "commands.give.failed.toomanyitems",
                vec![limit.into(), TranslateArg::Text(text)],
            ));
        }
        let total = u16::try_from(count).map_err(|_| CommandFailure::failed())?;
        let first = targets
            .players()
            .next()
            .ok_or_else(CommandFailure::failed)?;
        let given = i32::try_from(targets.players().count()).unwrap_or(i32::MAX);
        for target in targets.players() {
            if let Some(stack) = input.stack() {
                output.effect(
                    &mut gives,
                    GiveItems {
                        player: target.session,
                        order: GiveOrder {
                            item: stack.as_template().clone(),
                            count: total,
                        },
                    },
                );
            }
        }
        let message = if given == 1 {
            Text::translate_args(
                "commands.give.success.single",
                vec![
                    count.into(),
                    TranslateArg::Text(text),
                    TranslateArg::Text(first.display_name()),
                ],
            )
        } else {
            Text::translate_args(
                "commands.give.success.multiple",
                vec![count.into(), TranslateArg::Text(text), given.into()],
            )
        };
        output.success(&call.invocation, message, Feedback::SourceAndOperators);
        Ok(given)
    })
}

fn item_text(input: &ItemInput, items: &ItemTable) -> Result<Text, CommandFailure> {
    let Some(stack) = input.stack() else {
        let name = item_name(&ItemStack::new(input.kind(), Count::ONE), items).unwrap_or_default();
        return Ok(Text::translate(
            "chat.square_brackets",
            vec![Text::default().add_child(name)],
        ));
    };
    let id = items
        .name(NameTable::Item, stack.kind().0)
        .ok_or_else(CommandFailure::failed)?
        .to_buf();
    let saved = write_saved(stack.as_template(), items).map_err(|error| {
        tracing::error!("the saved form of a given item was not written: {error}");
        CommandFailure::failed()
    })?;
    let components = saved
        .get_compound("components")
        .cloned()
        .unwrap_or_default();
    let mut text = bracketed_name(stack, items);
    text.style.hover_event = Some(HoverEvent::ShowItem(Box::new(ItemHover {
        id,
        count: 1,
        components,
    })));
    Ok(text)
}

pub fn apply_give(worlds: &mut Worlds, GiveItems { player, order }: GiveItems) {
    if let Err(error) = worlds.give(player, order) {
        tracing::error!(?player, "a give did not apply: {error}");
    }
}
