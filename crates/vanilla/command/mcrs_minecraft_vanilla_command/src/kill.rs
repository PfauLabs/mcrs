use crate::damage::HitMob;
use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::EntityArgument;
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_damage::{DamageSource, Hit};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::EntityView;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, SelectionBuffers, SelfSource, targets_or_self,
};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

use crate::damage::damage_type_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RemoveEntity {
    target: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct KillElsewhere {
    player: PlayerSession,
    hit: Hit,
}

pub(crate) fn apply_elsewhere(worlds: &mut Worlds, KillElsewhere { player, hit }: KillElsewhere) {
    worlds.hit_elsewhere(player, hit);
}

pub(crate) fn apply(worlds: &mut Worlds, RemoveEntity { target }: RemoveEntity) {
    if !worlds.world_mut().despawn(target) {
        tracing::debug!(?target, "a killed entity is already gone");
    }
}

#[derive(Clone, Copy)]
pub(crate) struct KillCommand {
    targets: ArgumentHandle<EntityArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<KillCommand, BuildError> {
    let kill = registrar
        .literal(NodeId::ROOT, "kill")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .runs(())
        .id()?;
    let targets = registrar
        .arg(kill, "targets", EntityArgument::ENTITIES)
        .runs(())
        .id()?;
    Ok(KillCommand { targets })
}

pub(crate) fn run(
    In(call): In<Call<(), KillCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut hits: ResMut<EffectQueue<HitMob>>,
    mut kills_elsewhere: ResMut<EffectQueue<KillElsewhere>>,
    mut removals: ResMut<EffectQueue<RemoveEntity>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let damage_type = damage_type_id(&context, rl!("minecraft:generic_kill"))?;
    let hit = Hit::new(f32::MAX, DamageSource::of(damage_type));
    found.with(|targets| {
        targets_or_self(
            &context,
            &call.invocation,
            call.command.targets,
            "argument.entity.notfound.entity",
            SelfSource::Entity,
            DeadPlayers::Select,
            targets,
        )?;
        for victim in targets.iter() {
            let Some(target) = victim.hit_target() else {
                if let EntityView::Player(player) = victim {
                    output.effect(
                        &mut kills_elsewhere,
                        KillElsewhere {
                            player: player.session,
                            hit,
                        },
                    );
                }
                continue;
            };
            if let EntityView::Body { view, .. } = victim
                && (view.still || view.health.is_none())
            {
                output.effect(
                    &mut removals,
                    RemoveEntity {
                        target: target.entity,
                    },
                );
                continue;
            }
            output.effect(&mut hits, HitMob { target, hit });
        }
        let count = i32::try_from(targets.len()).unwrap_or(i32::MAX);
        let message = match (targets.first(), count) {
            (Some(target), 1) => {
                Text::translate("commands.kill.success.single", vec![target.display_name()])
            }
            _ => Text::translate_args("commands.kill.success.multiple", vec![count.into()]),
        };
        output.success(&call.invocation, message, Feedback::SourceAndOperators);
        Ok(count)
    })
}
