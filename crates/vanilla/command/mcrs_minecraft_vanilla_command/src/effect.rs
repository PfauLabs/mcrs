use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mcrs_command_reader::{BoolArgument, IntegerArgument};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::{ResourceOrTag, ResourceOrTagArgument};
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, Selector};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, Invocation};
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Optional, Worlds,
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
    DeadPlayers, EntityView, SelectionBuffers, SelfSource, VanillaContext, VanillaNode,
    VanillaNodesExt, parsed_targets_or_self,
};

const DEFAULT_TICKS: u32 = 600;
const TICKS_PER_SECOND: u32 = 20;
const TARGETS: EntityArgument = EntityArgument::ENTITIES;
const MOB_EFFECT: ResourceOrTagArgument = ResourceOrTagArgument {
    registry: rl!("minecraft:mob_effect"),
};
const SECONDS: IntegerArgument = IntegerArgument {
    min: 1,
    max: 1_000_000,
};
const AMPLIFIER: IntegerArgument = IntegerArgument { min: 0, max: 255 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Length {
    Default,
    Seconds(u32),
    Infinite,
}

impl Length {
    fn of(seconds: Option<i32>) -> Self {
        seconds.map_or(Self::Infinite, |seconds| {
            Self::Seconds(u32::try_from(seconds).unwrap_or(0))
        })
    }
}

#[derive(Default)]
struct Clear<'a> {
    targets: Option<Selector<'a>>,
    effect: Option<ResourceOrTag<'a>>,
}

impl Input for Clear<'_> {
    type At<'a> = Clear<'a>;
}

struct Give<'a> {
    targets: Selector<'a>,
    effect: ResourceOrTag<'a>,
    length: Length,
    amplifier: i32,
    hide: bool,
}

impl Input for Give<'_> {
    type At<'a> = Give<'a>;
}

impl<'a> Give<'a> {
    fn new(targets: Selector<'a>, effect: ResourceOrTag<'a>) -> Self {
        Self {
            targets,
            effect,
            length: Length::Default,
            amplifier: 0,
            hide: false,
        }
    }
}

pub(crate) fn add(app: &mut App) {
    app.add_command("effect", |effect| {
        let mut effect = effect.requires(CommandLevel::Gamemasters);
        effect
            .literal("clear")
            .runs_with(clear, |(), _| Clear::default())
            .arg("targets", TARGETS)
            .runs_with(clear, |(targets,), _| Clear {
                targets: Some(targets),
                effect: None,
            })
            .arg("effect", MOB_EFFECT)
            .runs_with(clear, |(targets, effect), _| Clear {
                targets: Some(targets),
                effect: Some(effect),
            });
        let mut give_node = effect.literal("give");
        let mut targets = give_node.arg("targets", TARGETS);
        let mut effect = targets
            .arg("effect", MOB_EFFECT)
            .runs_with(give, |(targets, effect), _| Give::new(targets, effect));
        give_tree(effect.arg("seconds", SECONDS).optional());
        give_tree(effect.literal("infinite").absent::<IntegerArgument>());
    });
}

type GivePath = (
    EntityArgument,
    ResourceOrTagArgument,
    Optional<IntegerArgument>,
);

fn give_tree(node: VanillaNode<GivePath>) {
    node.runs_with(give, |(targets, effect, seconds), _| Give {
        length: Length::of(seconds),
        ..Give::new(targets, effect)
    })
    .arg("amplifier", AMPLIFIER)
    .runs_with(give, |(targets, effect, seconds, amplifier), _| Give {
        length: Length::of(seconds),
        amplifier,
        ..Give::new(targets, effect)
    })
    .arg("hideParticles", BoolArgument)
    .runs_with(give, |(targets, effect, seconds, amplifier, hide), _| {
        Give {
            length: Length::of(seconds),
            amplifier,
            hide,
            ..Give::new(targets, effect)
        }
    });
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

#[derive(SystemParam)]
struct EffectView<'w, 's> {
    context: VanillaContext<'w, 's>,
    registries: Option<Res<'w, CurrentRegistries>>,
    held: Query<'w, 's, &'static ActiveEffects>,
    found: Local<'s, SelectionBuffers>,
}

impl EffectView<'_, '_> {
    fn kinds(&self, effect: ResourceOrTag<'_>) -> Result<Vec<MobEffect>, CommandFailure> {
        let kinds = kinds(self.registries.as_deref(), effect);
        if kinds.is_empty() {
            return Err(CommandFailure::translate(
                "commands.effect.no_effects",
                vec![],
            ));
        }
        Ok(kinds)
    }

    fn count(
        &mut self,
        invocation: &Invocation,
        selector: Option<&Selector>,
        mut change: impl FnMut(Living, Option<&ActiveEffects>, Option<&CurrentRegistries>) -> usize,
    ) -> Result<Tally, CommandFailure> {
        self.found.with(|targets| {
            parsed_targets_or_self(
                &self.context,
                &invocation.source,
                selector,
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
                let active = self.held.get(living.entity).ok();
                let count = change(living, active, self.registries.as_deref());
                if count > 0 {
                    tally.total += count;
                    tally.changed += 1;
                    tally.last = Some(view.display_name());
                }
            }
            Ok(tally)
        })
    }
}

fn clear(
    call: Call<Clear>,
    mut view: EffectView,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EffectEdit>>,
) -> CommandResult {
    let Clear { targets, effect } = call.input;
    let kinds = effect.map(|effect| view.kinds(effect)).transpose()?;
    let tally = view.count(call.invocation, targets.as_ref(), |living, active, _| {
        remove(
            &mut output,
            &mut edits,
            living.entity,
            active,
            kinds.as_deref(),
        )
    })?;
    let (message, result) = if kinds.is_some() {
        tally.counted(&CLEAR_SPECIFIC, None)?
    } else {
        tally.clear_all()?
    };
    output.success(call.invocation, message, Feedback::SourceAndOperators);
    Ok(result)
}

fn give(
    call: Call<Give>,
    mut view: EffectView,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EffectEdit>>,
) -> CommandResult {
    let Give {
        targets,
        effect,
        length,
        amplifier,
        hide,
    } = call.input;
    let amplifier = u8::try_from(amplifier).unwrap_or(u8::MAX);
    let effects: Vec<Effect> = view
        .kinds(effect)?
        .into_iter()
        .map(|kind| new_effect(kind, length, amplifier, hide))
        .collect();
    let tally = view.count(
        call.invocation,
        Some(&targets),
        |living, active, registries| {
            for effect in &effects {
                output.effect(
                    &mut edits,
                    EffectEdit {
                        target: living.entity,
                        action: EffectAction::Add(effect.clone()),
                    },
                );
            }
            add_count(active, &effects, registries, living.entity_type)
        },
    )?;
    let (message, result) = tally.counted(&GIVE, Some(effects.len()))?;
    output.success(call.invocation, message, Feedback::SourceAndOperators);
    Ok(result)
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
