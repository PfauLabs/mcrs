use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{CommandOutput, Feedback, NodeCall as Call};
use mcrs_minecraft_dimension_environment::attribute_trace::{AttributeTrace, TraceRow};
use mcrs_minecraft_dimension_environment::environment::{DimensionAttributes, EnvironmentContext};
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_environment_attribute::{ModifierText, ValueText};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_text::Text;
use mcrs_minecraft_text_flatten::NoHost;
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt};

pub(crate) fn add(app: &mut App) {
    app.add_command("environmentattribute", |root| {
        let mut root = root.requires(CommandLevel::Gamemasters);
        root.arg(
            "attribute",
            ResourceArgument {
                registry: rl!("minecraft:environment_attribute"),
            },
        )
        .literal("get")
        .runs_with(get, |(attribute,), _| attribute);
    });
}

fn get(
    call: Call<ResourceLocation>,
    context: VanillaContext,
    clocks: Res<WorldClocks>,
    mut output: CommandOutput,
    mut ticks: Local<Vec<i64>>,
) -> CommandResult {
    let attribute = EnvironmentAttribute::get(call.input).ok_or_else(CommandFailure::failed)?;
    let source = context.source(&call.invocation.source)?;
    let registry_lookup = context.lookup().registry_lookup();
    let (Some(registries), Some(dimension_type), Some(dimension)) = (
        registry_lookup.registries,
        registry_lookup.dimension_type,
        context.targets().dimensions.get(source.dimension),
    ) else {
        return Err(CommandFailure::failed());
    };
    let attributes = DimensionAttributes::of_dimension(registries, &dimension.key, dimension_type)
        .map_err(|error| {
            tracing::error!(%error, "the environment attributes of a dimension did not build");
            CommandFailure::failed()
        })?;
    attributes.clock_ticks(&clocks, &mut ticks);
    let trace = attributes.trace(attribute, &EnvironmentContext { ticks: &ticks });
    for line in lines(attribute, &trace) {
        output.success(call.invocation, Text::text(line), Feedback::Source);
    }
    Ok(1)
}

fn lines(attribute: EnvironmentAttribute, trace: &AttributeTrace) -> impl Iterator<Item = String> {
    let first = format!(
        "{} = {}",
        attribute.as_static_str(),
        ValueText::new(&trace.value, &NoHost)
    );
    std::iter::once(first).chain(trace.rows.iter().map(row_line))
}

fn row_line(row: &TraceRow) -> String {
    let mut line = String::from("  ");
    if let Some(index) = row.index {
        line.push_str(&format!("{index}. "));
    }
    line.push_str(row.kind.name());
    if let Some(modifier) = &row.modifier {
        line.push_str(&format!(
            " {}",
            ModifierText::new(modifier.operation, &modifier.argument, &NoHost)
        ));
    }
    line.push_str(&format!(" -> {}", ValueText::new(&row.value, &NoHost)));
    line
}
