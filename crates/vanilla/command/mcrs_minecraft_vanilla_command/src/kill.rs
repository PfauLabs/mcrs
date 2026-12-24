use crate::damage::HitMob;
use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, Selector};
use mcrs_minecraft_command_context::CommandResult;
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Worlds,
};
use mcrs_minecraft_damage::{DamageSource, Hit};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, EntityView, SelectionBuffers, SelfSource, VanillaContext, VanillaNodesExt,
    parsed_targets_or_self,
};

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

#[derive(Default)]
struct Victims<'a> {
    targets: Option<Selector<'a>>,
}

impl Input for Victims<'_> {
    type At<'a> = Victims<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("kill", |kill| {
        let mut kill = kill
            .requires(CommandLevel::Gamemasters)
            .runs_with(kill_victims, |(), _| Victims::default());
        kill.arg("targets", EntityArgument::ENTITIES)
            .runs_with(kill_victims, |(targets,), _| Victims {
                targets: Some(targets),
            });
    });
}

fn kill_victims(
    call: Call<Victims>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut hits: ResMut<EffectQueue<HitMob>>,
    mut kills_elsewhere: ResMut<EffectQueue<KillElsewhere>>,
    mut removals: ResMut<EffectQueue<RemoveEntity>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let Victims { targets: selector } = call.input;
    let damage_type = damage_type_id(&context, rl!("minecraft:generic_kill"))?;
    let hit = Hit::new(f32::MAX, DamageSource::of(damage_type));
    found.with(|targets| {
        parsed_targets_or_self(
            &context,
            &call.invocation.source,
            selector.as_ref(),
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
        output.success(call.invocation, message, Feedback::SourceAndOperators);
        Ok(count)
    })
}
