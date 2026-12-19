use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::DoubleArgument;
use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::EntityArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback, Worlds,
};
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, Attributes};
use mcrs_minecraft_entity_attribute::{AttributeSet, InstanceEdit};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::EntityView;
use mcrs_minecraft_vanilla_command_set::{DeadPlayers, SelectionBuffers, select};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

static NO_INSTANCES: AttributeSet = AttributeSet::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Branch {
    Get,
    BaseGet,
    BaseSet,
    BaseReset,
}

#[derive(Clone, Copy)]
pub(crate) struct AttributeCommand {
    target: ArgumentHandle<EntityArgument>,
    attribute: ArgumentHandle<ResourceArgument>,
    scale: ArgumentHandle<DoubleArgument>,
    base_scale: ArgumentHandle<DoubleArgument>,
    value: ArgumentHandle<DoubleArgument>,
}

struct Holder<'a> {
    entity: Entity,
    bases: AttributeBases,
    stored: Option<&'a AttributeSet>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
) -> Result<AttributeCommand, BuildError> {
    let root = registrar
        .literal(NodeId::ROOT, "attribute")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let target = registrar
        .arg(root, "target", EntityArgument::ONE_ENTITY)
        .id()?;
    let attribute = registrar
        .arg(
            target.node(),
            "attribute",
            ResourceArgument {
                registry: rl!("minecraft:attribute"),
            },
        )
        .id()?;
    let get = registrar
        .literal(attribute.node(), "get")
        .runs(Branch::Get)
        .id()?;
    let scale = registrar
        .arg(get, "scale", DoubleArgument::ANY)
        .runs(Branch::Get)
        .id()?;
    let base = registrar.literal(attribute.node(), "base").id()?;
    let set = registrar.literal(base, "set").id()?;
    let value = registrar
        .arg(set, "value", DoubleArgument::ANY)
        .runs(Branch::BaseSet)
        .id()?;
    let base_get = registrar.literal(base, "get").runs(Branch::BaseGet).id()?;
    let base_scale = registrar
        .arg(base_get, "scale", DoubleArgument::ANY)
        .runs(Branch::BaseGet)
        .id()?;
    registrar
        .literal(base, "reset")
        .runs(Branch::BaseReset)
        .id()?;
    Ok(AttributeCommand {
        target,
        attribute,
        scale,
        base_scale,
        value,
    })
}

pub(crate) fn apply(worlds: &mut Worlds, edit: AttributeEdit) {
    worlds.world_mut().trigger(edit);
}

pub(crate) fn run(
    In(call): In<Call<Branch, AttributeCommand>>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<AttributeEdit>>,
    attributes: Query<&Attributes>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let command = call.command;
    let location = context.arg(&call.invocation, command.attribute)?;
    let attribute = Attribute::get(location).ok_or_else(CommandFailure::failed)?;
    found.with(|targets| {
        let dead = match call.branch {
            Branch::Get | Branch::BaseGet => DeadPlayers::Select,
            Branch::BaseSet | Branch::BaseReset => DeadPlayers::Skip,
        };
        select(&context, &call.invocation, command.target, dead, targets)?;
        let view = targets
            .first()
            .ok_or_else(|| CommandFailure::translate("argument.entity.notfound.entity", vec![]))?;
        let name = view.display_name();
        let not_a_holder = || {
            CommandFailure::translate(
                "commands.attribute.failed.entity",
                vec![TranslateArg::Text(name.clone())],
            )
        };
        let holder = holder(view, &attributes).ok_or_else(not_a_holder)?;
        let set = holder.stored.unwrap_or(&NO_INSTANCES);
        let attribute_name = Text::translate(
            format!("attribute.name.{}", attribute.location().path()),
            vec![],
        );
        let (Some(base), Some(value), Some(type_base)) = (
            set.base(holder.bases, attribute),
            set.value(holder.bases, attribute),
            holder.bases.base(attribute),
        ) else {
            return Err(CommandFailure::translate(
                "commands.attribute.failed.no_attribute",
                vec![TranslateArg::Text(name), TranslateArg::Text(attribute_name)],
            ));
        };
        let (key, shown, result) = match call.branch {
            Branch::Get => {
                let scale = context.opt(&call.invocation, command.scale)?;
                let result = scaled(value, scale.unwrap_or(1.0));
                ("commands.attribute.value.get.success", value, result)
            }
            Branch::BaseGet => {
                let scale = context.opt(&call.invocation, command.base_scale)?;
                let result = scaled(base, scale.unwrap_or(1.0));
                ("commands.attribute.base_value.get.success", base, result)
            }
            Branch::BaseSet => {
                holder.stored.ok_or_else(not_a_holder)?;
                let new_base = context.arg(&call.invocation, command.value)?;
                let edit = edit(holder.entity, attribute, new_base);
                output.effect(&mut edits, edit);
                ("commands.attribute.base_value.set.success", new_base, 1)
            }
            Branch::BaseReset => {
                holder.stored.ok_or_else(not_a_holder)?;
                let edit = edit(holder.entity, attribute, type_base);
                output.effect(&mut edits, edit);
                ("commands.attribute.base_value.reset.success", type_base, 1)
            }
        };
        output.success(
            &call.invocation,
            Text::translate_args(
                key,
                vec![
                    TranslateArg::Text(attribute_name),
                    TranslateArg::Text(name),
                    TranslateArg::Number(NbtTag::Double(shown)),
                ],
            ),
            Feedback::Source,
        );
        Ok(result)
    })
}

fn holder<'a>(view: EntityView<'_>, attributes: &'a Query<&Attributes>) -> Option<Holder<'a>> {
    match view {
        EntityView::Player(player) => {
            let entity = player.entity?;
            let instances = attributes.get(entity).ok()?.instances();
            Some(Holder {
                entity,
                bases: instances.bases(),
                stored: Some(instances.set()),
            })
        }
        EntityView::Body { view, .. } => Some(Holder {
            entity: view.entity,
            bases: mcrs_minecraft_entity::attribute_bases(view.entity_type)?,
            stored: attributes
                .get(view.entity)
                .ok()
                .map(|attributes| attributes.instances().set()),
        }),
    }
}

fn edit(target: Entity, attribute: Attribute, base: f64) -> AttributeEdit {
    AttributeEdit::instance(target, attribute, InstanceEdit::SetBase(base))
}

fn scaled(number: f64, scale: f64) -> i32 {
    (number * scale) as i32
}
