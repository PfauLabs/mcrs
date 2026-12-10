use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::Vec3Argument;
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, Feedback};
use mcrs_minecraft_dimension_environment::attribute_trace::{AttributeTrace, TraceRow};
use mcrs_minecraft_dimension_environment::environment::{DimensionAttributes, EnvironmentContext};
use mcrs_minecraft_environment::WorldClocks;
use mcrs_minecraft_environment_attribute::{ModifierText, ValueText};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_text_flatten::NoHost;
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Branch {
    Get,
}

#[derive(Clone, Copy)]
pub(crate) struct EnvironmentAttributeCommand {
    attribute: ArgumentHandle<ResourceArgument>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
) -> Result<EnvironmentAttributeCommand, BuildError> {
    let root = registrar
        .literal(NodeId::ROOT, "environmentattribute")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let attribute = registrar
        .arg(
            root,
            "attribute",
            ResourceArgument {
                registry: rl!("minecraft:environment_attribute"),
            },
        )
        .id()?;
    let get = registrar
        .literal(attribute.node(), "get")
        .runs(Branch::Get)
        .id()?;
    registrar
        .arg(get, "pos", Vec3Argument::CENTERED)
        .runs(Branch::Get)
        .id()?;
    Ok(EnvironmentAttributeCommand { attribute })
}

pub(crate) fn run(
    In(call): In<Call<Branch, EnvironmentAttributeCommand>>,
    context: VanillaContext,
    clocks: Res<WorldClocks>,
    mut output: CommandOutput,
    mut ticks: Local<Vec<i64>>,
) -> CommandResult {
    let location = context.arg(&call.invocation, call.command.attribute)?;
    let attribute = EnvironmentAttribute::get(location).ok_or_else(CommandFailure::failed)?;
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
    let stack = attributes
        .stack(attribute)
        .ok_or_else(CommandFailure::failed)?;
    attributes.clock_ticks(&clocks, &mut ticks);
    let trace = stack.trace(&EnvironmentContext { ticks: &ticks });
    for line in lines(attribute, &trace) {
        output.success(&call.invocation, Text::text(line), Feedback::Source);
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
