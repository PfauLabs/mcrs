use crate::select::{DeadPlayers, SelectionBuffers, select};
use bevy_ecs::prelude::*;
use bevy_ecs::world::World;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::FloatArgument;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{Candidate, EntityArgument};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_damage::{DamageSource, DamageTypeRules, Hit, HitOutcome, preview};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::{
    CommandHits, Defences, Health, HitTarget, HurtTimers, time_before_tick,
};
use mcrs_minecraft_engine_tick::TickState;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

const DAMAGE_TYPE: ResourceLocation<'static> = rl!("minecraft:damage_type");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitMob {
    pub target: HitTarget,
    pub hit: Hit,
}

pub(crate) fn apply(worlds: &mut Worlds, HitMob { target, hit }: HitMob) {
    let world: &mut World = worlds.world_mut();
    let tick = time_before_tick(
        world.get_resource::<GameTime>(),
        world.get_resource::<TickState>(),
    );
    let Some(mut hits) = world.get_resource_mut::<CommandHits>() else {
        tracing::debug!(?target, "a command hit finds no hit queue; it does nothing");
        return;
    };
    hits.0
        .push(target, WriterKey::Command { sequence: 0 }, tick, hit, None);
}

#[derive(Clone, Copy)]
pub(crate) struct DamageCommand {
    target: ArgumentHandle<EntityArgument>,
    amount: ArgumentHandle<FloatArgument>,
    damage_type: ArgumentHandle<ResourceArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, ()>,
) -> Result<DamageCommand, BuildError> {
    let damage = registrar
        .literal(NodeId::ROOT, "damage")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let target = registrar
        .arg(damage, "target", EntityArgument::ONE_ENTITY)
        .id()?;
    let amount = registrar
        .arg(
            target.node(),
            "amount",
            FloatArgument {
                min: 0.0,
                max: f32::MAX,
            },
        )
        .runs(())
        .id()?;
    let damage_type = registrar
        .arg(
            amount.node(),
            "damageType",
            ResourceArgument {
                registry: DAMAGE_TYPE,
            },
        )
        .runs(())
        .id()?;
    Ok(DamageCommand {
        target,
        amount,
        damage_type,
    })
}

pub(crate) fn damage_type_id(
    context: &VanillaContext,
    name: ResourceLocation<'_>,
) -> Result<u32, CommandFailure> {
    context
        .lookup()
        .registry_lookup()
        .id(DAMAGE_TYPE, name)
        .map(u32::from)
        .ok_or_else(CommandFailure::failed)
}

pub(crate) fn run(
    In(call): In<Call<(), DamageCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut hits: ResMut<EffectQueue<HitMob>>,
    living: Query<(&Health, &HurtTimers)>,
    defences: Defences,
    types: Option<Res<DamageTypeRules>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let command = call.command;
    let amount = context.arg(&call.invocation, command.amount)?;
    let damage_type = match context.opt(&call.invocation, command.damage_type)? {
        Some(name) => damage_type_id(&context, name)?,
        None => damage_type_id(&context, rl!("minecraft:generic"))?,
    };
    found.with(|targets| {
        select(
            &context,
            &call.invocation,
            command.target,
            DeadPlayers::Skip,
            targets,
        )?;
        let view = targets
            .first()
            .ok_or_else(|| CommandFailure::translate("argument.entity.notfound.entity", vec![]))?;
        let Some((target, health, timers)) =
            view.hit_target()
                .filter(|_| view.alive())
                .and_then(|target| {
                    let (health, timers) = living.get(target.entity).ok()?;
                    Some((target, health.state(), timers.state()))
                })
        else {
            return Err(CommandFailure::translate(
                "commands.damage.invulnerable",
                vec![],
            ));
        };
        let hit = Hit::new(amount, DamageSource::of(damage_type));
        output.effect(&mut hits, HitMob { target, hit });
        let no_rules = DamageTypeRules::default();
        let types = types.as_deref().unwrap_or(&no_rules);
        let target_defences = defences.of(target.entity);
        let report = preview(
            health,
            timers,
            target_defences.gate,
            || target_defences.defence(),
            types,
            hit,
        );
        if report.outcome == HitOutcome::Rejected {
            return Err(CommandFailure::translate(
                "commands.damage.invulnerable",
                vec![],
            ));
        }
        output.success(
            &call.invocation,
            Text::translate_args(
                "commands.damage.success",
                vec![amount.into(), TranslateArg::Text(view.display_name())],
            ),
            Feedback::SourceAndOperators,
        );
        Ok(1)
    })
}
