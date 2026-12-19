use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::{BoolArgument, IntegerArgument};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument::{ResourceOrTag, ResourceOrTagArgument};
use mcrs_minecraft_command_argument_vanilla::EntityArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_engine_mob_effect::{EffectAction, EffectEdit};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_mob_effect::{
    ActiveEffects, Effect, EffectChange, EffectDuration, EffectFlags, EffectOutcome,
};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::{TagKey, rl};
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, EntityView, SelectionBuffers, SelfSource, targets_or_self,
};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

const DEFAULT_TICKS: u32 = 600;
const TICKS_PER_SECOND: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Branch {
    Clear,
    ClearSpecific,
    Give,
    GiveSeconds,
    GiveInfinite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Length {
    Default,
    Seconds(u32),
    Infinite,
}

#[derive(Clone, Copy)]
pub(crate) struct EffectCommand {
    clear_targets: ArgumentHandle<EntityArgument>,
    clear_effect: ArgumentHandle<ResourceOrTagArgument>,
    give_targets: ArgumentHandle<EntityArgument>,
    give_effect: ArgumentHandle<ResourceOrTagArgument>,
    seconds: ArgumentHandle<IntegerArgument>,
    seconds_amplifier: ArgumentHandle<IntegerArgument>,
    seconds_hide: ArgumentHandle<BoolArgument>,
    infinite_amplifier: ArgumentHandle<IntegerArgument>,
    infinite_hide: ArgumentHandle<BoolArgument>,
}

const MOB_EFFECT: ResourceOrTagArgument = ResourceOrTagArgument {
    registry: rl!("minecraft:mob_effect"),
};

const AMPLIFIER: IntegerArgument = IntegerArgument { min: 0, max: 255 };

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
) -> Result<EffectCommand, BuildError> {
    let root = registrar
        .literal(NodeId::ROOT, "effect")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let clear = registrar.literal(root, "clear").runs(Branch::Clear).id()?;
    let clear_targets = registrar
        .arg(clear, "targets", EntityArgument::ENTITIES)
        .runs(Branch::Clear)
        .id()?;
    let clear_effect = registrar
        .arg(clear_targets.node(), "effect", MOB_EFFECT)
        .runs(Branch::ClearSpecific)
        .id()?;
    let give = registrar.literal(root, "give").id()?;
    let give_targets = registrar
        .arg(give, "targets", EntityArgument::ENTITIES)
        .id()?;
    let give_effect = registrar
        .arg(give_targets.node(), "effect", MOB_EFFECT)
        .runs(Branch::Give)
        .id()?;
    let seconds = registrar
        .arg(
            give_effect.node(),
            "seconds",
            IntegerArgument {
                min: 1,
                max: 1_000_000,
            },
        )
        .runs(Branch::GiveSeconds)
        .id()?;
    let seconds_amplifier = registrar
        .arg(seconds.node(), "amplifier", AMPLIFIER)
        .runs(Branch::GiveSeconds)
        .id()?;
    let seconds_hide = registrar
        .arg(seconds_amplifier.node(), "hideParticles", BoolArgument)
        .runs(Branch::GiveSeconds)
        .id()?;
    let infinite = registrar
        .literal(give_effect.node(), "infinite")
        .runs(Branch::GiveInfinite)
        .id()?;
    let infinite_amplifier = registrar
        .arg(infinite, "amplifier", AMPLIFIER)
        .runs(Branch::GiveInfinite)
        .id()?;
    let infinite_hide = registrar
        .arg(infinite_amplifier.node(), "hideParticles", BoolArgument)
        .runs(Branch::GiveInfinite)
        .id()?;
    Ok(EffectCommand {
        clear_targets,
        clear_effect,
        give_targets,
        give_effect,
        seconds,
        seconds_amplifier,
        seconds_hide,
        infinite_amplifier,
        infinite_hide,
    })
}

pub(crate) fn apply(worlds: &mut Worlds, edit: EffectEdit) {
    worlds.world_mut().write_message(edit);
}

fn is_instant(kind: MobEffect) -> bool {
    matches!(
        kind,
        MobEffect::InstantHealth | MobEffect::InstantDamage | MobEffect::Saturation
    )
}

fn duration(kind: MobEffect, length: Length) -> EffectDuration {
    match (length, is_instant(kind)) {
        (Length::Infinite, _) => EffectDuration::Infinite,
        (Length::Default, true) => EffectDuration::Ticks(1),
        (Length::Default, false) => EffectDuration::Ticks(DEFAULT_TICKS),
        (Length::Seconds(seconds), true) => EffectDuration::Ticks(seconds),
        (Length::Seconds(seconds), false) => {
            EffectDuration::Ticks(seconds.saturating_mul(TICKS_PER_SECOND))
        }
    }
}

fn new_effect(kind: MobEffect, length: Length, amplifier: u8, hide: bool) -> Effect {
    Effect::new(
        kind,
        amplifier,
        duration(kind, length),
        EffectFlags {
            ambient: false,
            visible: !hide,
            icon: !hide,
        },
    )
}

fn kinds(registries: Option<&CurrentRegistries>, argument: ResourceOrTag<'_>) -> Vec<MobEffect> {
    match argument {
        ResourceOrTag::Entry(location) => MobEffect::get(location).into_iter().collect(),
        ResourceOrTag::Tag(location) => {
            let Some(tags) = registries.and_then(|registries| registries.tags::<MobEffect>())
            else {
                return Vec::new();
            };
            let Some(tag) = tags.id(TagKey::new(location)) else {
                return Vec::new();
            };
            tags.members(tag).filter_map(MobEffect::from_id).collect()
        }
    }
}

struct Living {
    entity: Entity,
    entity_type: EntityType,
}

fn living(view: EntityView<'_>) -> Option<Living> {
    match view {
        EntityView::Player(player) => player.entity.map(|entity| Living {
            entity,
            entity_type: EntityType::Player,
        }),
        EntityView::Body { view, .. } => view.mob.is_some().then_some(Living {
            entity: view.entity,
            entity_type: view.entity_type,
        }),
    }
}

fn add_count(
    held: Option<&ActiveEffects>,
    effects: &[Effect],
    registries: Option<&CurrentRegistries>,
    entity_type: EntityType,
) -> usize {
    let mut scratch = held.cloned().unwrap_or_default();
    let mut changes: Vec<EffectChange> = Vec::new();
    let admits = |kind| {
        !registries.is_some_and(|registries| {
            mcrs_minecraft_mob_effect::immune(registries, entity_type, kind)
        })
    };
    effects
        .iter()
        .filter(|effect| {
            scratch.add((*effect).clone(), admits, &mut changes) == EffectOutcome::Changed
        })
        .count()
}

fn give_effects(
    context: &VanillaContext,
    call: &Call<Branch, EffectCommand>,
    kinds: &[MobEffect],
) -> Result<Vec<Effect>, CommandFailure> {
    let command = call.command;
    let invocation = &call.invocation;
    let (length, amplifier, hide) = match call.branch {
        Branch::GiveSeconds => (
            Length::Seconds(
                context
                    .arg(invocation, command.seconds)
                    .map(|seconds| u32::try_from(seconds).unwrap_or(0))?,
            ),
            context.opt(invocation, command.seconds_amplifier)?,
            context.opt(invocation, command.seconds_hide)?,
        ),
        Branch::GiveInfinite => (
            Length::Infinite,
            context.opt(invocation, command.infinite_amplifier)?,
            context.opt(invocation, command.infinite_hide)?,
        ),
        _ => (Length::Default, None, None),
    };
    let amplifier = u8::try_from(amplifier.unwrap_or(0)).unwrap_or(u8::MAX);
    let hide = hide.unwrap_or(false);
    Ok(kinds
        .iter()
        .map(|&kind| new_effect(kind, length, amplifier, hide))
        .collect())
}

fn effect_kinds(
    context: &VanillaContext,
    call: &Call<Branch, EffectCommand>,
    handle: ArgumentHandle<ResourceOrTagArgument>,
    registries: Option<&CurrentRegistries>,
) -> Result<Vec<MobEffect>, CommandFailure> {
    let argument = context.arg(&call.invocation, handle)?;
    let kinds = kinds(registries, argument);
    if kinds.is_empty() {
        return Err(CommandFailure::translate(
            "commands.effect.no_effects",
            vec![],
        ));
    }
    Ok(kinds)
}

enum Op {
    ClearAll,
    ClearSome(Vec<MobEffect>),
    Give(Vec<Effect>),
}

fn remove(
    output: &mut CommandOutput,
    edits: &mut EffectQueue<EffectEdit>,
    target: Entity,
    active: Option<&ActiveEffects>,
    kinds: Option<&[MobEffect]>,
) -> usize {
    let Some(active) = active else {
        return 0;
    };
    let Some(kinds) = kinds else {
        if active.is_empty() {
            return 0;
        }
        output.effect(
            edits,
            EffectEdit {
                target,
                action: EffectAction::Clear,
            },
        );
        return 1;
    };
    let mut removed = 0;
    for &kind in kinds.iter().filter(|&&kind| active.get(kind).is_some()) {
        removed += 1;
        output.effect(
            edits,
            EffectEdit {
                target,
                action: EffectAction::Remove(kind),
            },
        );
    }
    removed
}

pub(crate) fn run(
    In(call): In<Call<Branch, EffectCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    registries: Option<Res<CurrentRegistries>>,
    held: Query<&ActiveEffects>,
    mut edits: ResMut<EffectQueue<EffectEdit>>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let command = call.command;
    let registries = registries.as_deref();
    let (targets_handle, op) = match call.branch {
        Branch::Clear => (command.clear_targets, Op::ClearAll),
        Branch::ClearSpecific => {
            let kinds = effect_kinds(&context, &call, command.clear_effect, registries)?;
            (command.clear_targets, Op::ClearSome(kinds))
        }
        Branch::Give | Branch::GiveSeconds | Branch::GiveInfinite => {
            let kinds = effect_kinds(&context, &call, command.give_effect, registries)?;
            let effects = give_effects(&context, &call, &kinds)?;
            (command.give_targets, Op::Give(effects))
        }
    };
    found.with(|targets| {
        targets_or_self(
            &context,
            &call.invocation,
            targets_handle,
            "argument.entity.notfound.entity",
            SelfSource::Entity,
            DeadPlayers::Select,
            targets,
        )?;
        if targets.iter().any(|view| view.entity().is_none()) {
            return Err(CommandFailure::failed());
        }
        let mut tally = Tally::default();
        for view in targets.iter() {
            tally.visit(view);
            let Some(living) = living(view) else {
                continue;
            };
            let active = held.get(living.entity).ok();
            let count = match &op {
                Op::ClearAll => remove(&mut output, &mut edits, living.entity, active, None),
                Op::ClearSome(kinds) => {
                    remove(&mut output, &mut edits, living.entity, active, Some(kinds))
                }
                Op::Give(effects) => {
                    for effect in effects {
                        output.effect(
                            &mut edits,
                            EffectEdit {
                                target: living.entity,
                                action: EffectAction::Add(effect.clone()),
                            },
                        );
                    }
                    add_count(active, effects, registries, living.entity_type)
                }
            };
            if count > 0 {
                tally.total += count;
                tally.changed += 1;
                tally.last = Some(view.display_name());
            }
        }
        let outcome = match &op {
            Op::ClearAll => tally.clear_all(),
            Op::ClearSome(_) => tally.counted(&CLEAR_SPECIFIC, None),
            Op::Give(effects) => tally.counted(&GIVE, Some(effects.len())),
        };
        let (message, result) = outcome?;
        output.success(&call.invocation, message, Feedback::SourceAndOperators);
        Ok(result)
    })
}

#[derive(Default)]
struct Tally {
    targets: usize,
    changed: usize,
    total: usize,
    first: Option<Text>,
    last: Option<Text>,
}

struct Keys {
    failed_single: &'static str,
    failed_multiple: &'static str,
    success_single: &'static str,
    success_multiple: &'static str,
}

const GIVE: Keys = Keys {
    failed_single: "commands.effect.give.failed.single",
    failed_multiple: "commands.effect.give.failed.multiple",
    success_single: "commands.effect.give.success.single",
    success_multiple: "commands.effect.give.success.multiple",
};

const CLEAR_SPECIFIC: Keys = Keys {
    failed_single: "commands.effect.clear.specific.failed.single",
    failed_multiple: "commands.effect.clear.specific.failed.multiple",
    success_single: "commands.effect.clear.specific.success.single",
    success_multiple: "commands.effect.clear.specific.success.multiple",
};

type Reply = Result<(Text, i32), CommandFailure>;

impl Tally {
    fn visit(&mut self, view: EntityView<'_>) {
        self.targets += 1;
        if self.first.is_none() {
            self.first = Some(view.display_name());
        }
    }

    fn only_target(&self) -> TranslateArg {
        TranslateArg::Text(self.first.clone().unwrap_or_default())
    }

    fn changed_target(&self) -> TranslateArg {
        TranslateArg::Text(self.last.clone().unwrap_or_default())
    }

    fn total(&self) -> i32 {
        i32::try_from(self.total).unwrap_or(i32::MAX)
    }

    fn changed(&self) -> i32 {
        i32::try_from(self.changed).unwrap_or(i32::MAX)
    }

    fn counted(&self, keys: &Keys, leading: Option<usize>) -> Reply {
        if self.total == 0 {
            let mut args: Vec<TranslateArg> = leading.map(int).into_iter().collect();
            let failure = if self.targets == 1 {
                args.push(self.only_target());
                CommandFailure::translate(keys.failed_single, args)
            } else {
                args.push(int(self.targets));
                CommandFailure::translate(keys.failed_multiple, args)
            };
            return Err(failure);
        }
        let message = if self.changed == 1 {
            Text::translate_args(
                keys.success_single,
                vec![int(self.total), self.changed_target()],
            )
        } else {
            Text::translate_args(
                keys.success_multiple,
                vec![int(self.total), int(self.changed)],
            )
        };
        Ok((message, self.total()))
    }

    fn clear_all(&self) -> Reply {
        if self.changed == 0 {
            return Err(CommandFailure::translate(
                "commands.effect.clear.everything.failed",
                vec![],
            ));
        }
        let message = if self.changed == 1 {
            Text::translate_args(
                "commands.effect.clear.everything.success.single",
                vec![self.changed_target()],
            )
        } else {
            Text::translate_args(
                "commands.effect.clear.everything.success.multiple",
                vec![int(self.changed)],
            )
        };
        Ok((message, self.changed()))
    }
}

fn int(number: usize) -> TranslateArg {
    TranslateArg::from(i32::try_from(number).unwrap_or(i32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_follows_the_form_and_the_instant_kinds() {
        let ticks = EffectDuration::Ticks;
        let cases = [
            (MobEffect::Speed, Length::Default, ticks(600)),
            (MobEffect::InstantHealth, Length::Default, ticks(1)),
            (MobEffect::Speed, Length::Seconds(10), ticks(200)),
            (MobEffect::Saturation, Length::Seconds(1000), ticks(1000)),
            (
                MobEffect::Speed,
                Length::Seconds(1_000_000),
                ticks(20_000_000),
            ),
            (MobEffect::Haste, Length::Infinite, EffectDuration::Infinite),
            (
                MobEffect::InstantDamage,
                Length::Infinite,
                EffectDuration::Infinite,
            ),
        ];
        for (kind, length, expected) in cases {
            assert_eq!(duration(kind, length), expected, "{kind:?} {length:?}");
        }
    }

    #[test]
    fn hiding_particles_hides_the_icon_too() {
        let flags = |hide| {
            new_effect(MobEffect::Speed, Length::Default, 0, hide)
                .level
                .flags
        };
        assert_eq!(
            flags(true),
            EffectFlags {
                ambient: false,
                visible: false,
                icon: false
            }
        );
        assert_eq!(flags(false), EffectFlags::default());
    }
}
