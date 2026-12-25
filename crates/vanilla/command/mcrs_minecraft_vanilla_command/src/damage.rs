use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::world::World;
use mcrs_command_reader::FloatArgument;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{Candidate, EntityArgument, Selector};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{Call, CommandOutput, EffectQueue, Feedback, Input, Worlds};
use mcrs_minecraft_damage::{DamageSource, DamageTypeRules, Hit, HitOutcome, preview};
use mcrs_minecraft_engine_damage::{
    CommandHits, Defences, DefendedHit, Health, HitOrigin, HitTarget, HurtTimers,
};
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, SelectionBuffers, VanillaContext, VanillaNodesExt, select,
};

const DAMAGE_TYPE: ResourceLocation<'static> = rl!("minecraft:damage_type");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitMob {
    pub target: HitTarget,
    pub hit: Hit,
}

pub(crate) fn apply(worlds: &mut Worlds, HitMob { target, hit }: HitMob) {
    let world: &mut World = worlds.world_mut();
    let Some(mut hits) = world.get_resource_mut::<CommandHits>() else {
        tracing::debug!(?target, "a command hit finds no hit queue; it does nothing");
        return;
    };
    hits.push(
        target,
        WriterKey::Command { sequence: 0 },
        hit,
        HitOrigin::Other,
    );
}

struct Harm<'a> {
    target: Selector<'a>,
    amount: f32,
    damage_type: Option<ResourceLocation<'a>>,
}

impl Input for Harm<'_> {
    type At<'a> = Harm<'a>;
}

impl<'a> Harm<'a> {
    fn new(target: Selector<'a>, amount: f32) -> Self {
        Self {
            target,
            amount,
            damage_type: None,
        }
    }
}

pub(crate) fn add(app: &mut App) {
    app.add_command("damage", |damage| {
        let mut damage = damage.requires(CommandLevel::Gamemasters);
        damage
            .arg("target", EntityArgument::ONE_ENTITY)
            .arg(
                "amount",
                FloatArgument {
                    min: 0.0,
                    max: f32::MAX,
                },
            )
            .runs_with(harm, |(target, amount), _| Harm::new(target, amount))
            .arg(
                "damageType",
                ResourceArgument {
                    registry: DAMAGE_TYPE,
                },
            )
            .runs_with(harm, |(target, amount, damage_type), _| Harm {
                damage_type: Some(damage_type),
                ..Harm::new(target, amount)
            });
    });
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

fn harm(
    call: Call<Harm>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut hits: ResMut<EffectQueue<HitMob>>,
    living: Query<(&Health, &HurtTimers)>,
    defences: Defences,
    types: Option<Res<DamageTypeRules>>,
    mut found: Local<SelectionBuffers>,
    mut scratch: Local<PredicateScratch>,
) -> CommandResult {
    let Harm {
        target,
        amount,
        damage_type,
    } = call.input;
    let damage_type = damage_type_id(&context, damage_type.unwrap_or(rl!("minecraft:generic")))?;
    found.with(|targets| {
        select(
            &context,
            &call.invocation.source,
            &target,
            DeadPlayers::Skip,
            targets,
        )?;
        let view = targets
            .first()
            .ok_or_else(|| CommandFailure::translate("argument.entity.notfound.entity", vec![]))?;
        if view.entity().is_none() {
            return Err(CommandFailure::failed());
        }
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
            || {
                target_defences.defence(
                    DefendedHit {
                        target,
                        source: hit.source,
                        tick: 0,
                        sequence: 0,
                    },
                    &mut scratch,
                )
            },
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
            call.invocation,
            Text::translate_args(
                "commands.damage.success",
                vec![amount.into(), TranslateArg::Text(view.display_name())],
            ),
            Feedback::SourceAndOperators,
        );
        Ok(1)
    })
}
