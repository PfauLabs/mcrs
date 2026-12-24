use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_command_reader::{BoolArgument, IntegerArgument};
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call,
};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_shared::ServerEdit;
use mcrs_minecraft_game_rule::{GameRuleDefinition, GameRuleValueType};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_text::{IntoText, Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::VanillaNodesExt;

struct Queried(GameRule);

impl Input for Queried {
    type At<'a> = Queried;
}

struct Assigned {
    rule: GameRule,
    value: i32,
}

impl Input for Assigned {
    type At<'a> = Assigned;
}

fn short_name(rule: GameRule) -> &'static str {
    let name = rule.as_static_str();
    name.split_once(':').map_or(name, |(_, path)| path)
}

pub(crate) fn add(app: &mut App) {
    app.add_command("gamerule", |gamerule| {
        let mut gamerule = gamerule.requires(CommandLevel::Gamemasters);
        for &rule in GameRule::ALL {
            let definition = GameRuleDefinition::of(rule);
            if !definition.required_features.is_empty() {
                continue;
            }
            for name in [short_name(rule), rule.as_static_str()] {
                let mut named = gamerule
                    .literal(name)
                    .in_any_world()
                    .runs_with(query, move |(), _| Queried(rule));
                match definition.value {
                    GameRuleValueType::Bool { .. } => {
                        named.arg("value", BoolArgument).in_any_world().runs_with(
                            set,
                            move |(value,), _| Assigned {
                                rule,
                                value: i32::from(value),
                            },
                        );
                    }
                    GameRuleValueType::Int { min, max, .. } => {
                        named
                            .arg("value", IntegerArgument { min, max })
                            .in_any_world()
                            .runs_with(set, move |(value,), _| Assigned { rule, value });
                    }
                }
            }
        }
    });
}

fn value_text(rule: GameRule, value: i32) -> String {
    match GameRuleDefinition::of(rule).value {
        GameRuleValueType::Bool { .. } => (value != 0).to_string(),
        GameRuleValueType::Int { .. } => value.to_string(),
    }
}

fn result_of(rule: GameRule, value: i32) -> i32 {
    match GameRuleDefinition::of(rule).value {
        GameRuleValueType::Bool { .. } => i32::from(value != 0),
        GameRuleValueType::Int { .. } => value,
    }
}

fn current_value(rules: Option<Res<GameRules>>, rule: GameRule) -> i32 {
    rules.map_or_else(|| GameRules::default().get(rule), |rules| rules.get(rule))
}

fn query(
    call: Call<Queried>,
    rules: Option<Res<GameRules>>,
    mut output: CommandOutput,
) -> CommandResult {
    let Queried(rule) = call.input;
    let value = current_value(rules, rule);
    output.success(
        call.invocation,
        Text::translate(
            "commands.gamerule.query",
            vec![
                short_name(rule).into_text(),
                value_text(rule, value).into_text(),
            ],
        ),
        Feedback::Source,
    );
    Ok(result_of(rule, value))
}

fn set(
    call: Call<Assigned>,
    rules: Option<Res<GameRules>>,
    mut output: CommandOutput,
    mut changes: ResMut<EffectQueue<ServerEdit>>,
) -> CommandResult {
    let Assigned { rule, value } = call.input;
    let args = vec![
        TranslateArg::Text(short_name(rule).into_text()),
        TranslateArg::Text(value_text(rule, value).into_text()),
    ];
    if current_value(rules, rule) == value {
        return Err(CommandFailure::translate("commands.gamerule.not_set", args));
    }
    output.effect(&mut changes, ServerEdit::GameRule { rule, value });
    output.success(
        call.invocation,
        Text::translate_args("commands.gamerule.set", args),
        Feedback::SourceAndOperators,
    );
    Ok(result_of(rule, value))
}
