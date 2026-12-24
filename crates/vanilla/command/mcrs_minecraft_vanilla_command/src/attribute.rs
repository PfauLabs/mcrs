use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_command_reader::DoubleArgument;
use mcrs_minecraft_attribute_key::AttributeBases;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_argument::ResourceArgument;
use mcrs_minecraft_command_argument_vanilla::{EntityArgument, Selector};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Worlds,
};
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, Attributes};
use mcrs_minecraft_entity_attribute::{AttributeSet, InstanceEdit};
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::{ResourceLocation, rl};
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{
    DeadPlayers, EntityView, SelectionBuffers, VanillaContext, VanillaNodesExt, select_parsed,
};

static NO_INSTANCES: AttributeSet = AttributeSet::new();

struct Request<'a> {
    target: Selector<'a>,
    attribute: ResourceLocation<'a>,
    action: Action,
}

#[derive(Clone, Copy)]
enum Action {
    Get { scale: f64 },
    BaseGet { scale: f64 },
    BaseSet(f64),
    BaseReset,
}

impl Input for Request<'_> {
    type At<'a> = Request<'a>;
}

impl<'a> Request<'a> {
    fn new(target: Selector<'a>, attribute: ResourceLocation<'a>, action: Action) -> Self {
        Self {
            target,
            attribute,
            action,
        }
    }
}

struct Holder<'a> {
    entity: Entity,
    bases: AttributeBases,
    stored: Option<&'a AttributeSet>,
}

pub(crate) fn add(app: &mut App) {
    app.add_command("attribute", |root| {
        let mut root = root.requires(CommandLevel::Gamemasters);
        let mut target = root.arg("target", EntityArgument::ONE_ENTITY);
        let mut attribute = target.arg(
            "attribute",
            ResourceArgument {
                registry: rl!("minecraft:attribute"),
            },
        );
        attribute
            .literal("get")
            .runs_with(access_attribute, |(target, attribute), _| {
                Request::new(target, attribute, Action::Get { scale: 1.0 })
            })
            .arg("scale", DoubleArgument::ANY)
            .runs_with(access_attribute, |(target, attribute, scale), _| {
                Request::new(target, attribute, Action::Get { scale })
            });
        let mut base = attribute.literal("base");
        base.literal("set")
            .arg("value", DoubleArgument::ANY)
            .runs_with(access_attribute, |(target, attribute, value), _| {
                Request::new(target, attribute, Action::BaseSet(value))
            });
        base.literal("get")
            .runs_with(access_attribute, |(target, attribute), _| {
                Request::new(target, attribute, Action::BaseGet { scale: 1.0 })
            })
            .arg("scale", DoubleArgument::ANY)
            .runs_with(access_attribute, |(target, attribute, scale), _| {
                Request::new(target, attribute, Action::BaseGet { scale })
            });
        base.literal("reset")
            .runs_with(access_attribute, |(target, attribute), _| {
                Request::new(target, attribute, Action::BaseReset)
            });
    });
}

pub(crate) fn apply(worlds: &mut Worlds, edit: AttributeEdit) {
    worlds.world_mut().trigger(edit);
}

fn access_attribute(
    call: Call<Request>,
    context: VanillaContext,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<AttributeEdit>>,
    attributes: Query<&Attributes>,
    mut found: Local<SelectionBuffers>,
) -> CommandResult {
    let Request {
        target,
        attribute: location,
        action,
    } = call.input;
    let attribute = Attribute::get(location).ok_or_else(CommandFailure::failed)?;
    found.with(|targets| {
        let dead = match action {
            Action::Get { .. } | Action::BaseGet { .. } => DeadPlayers::Select,
            Action::BaseSet(_) | Action::BaseReset => DeadPlayers::Skip,
        };
        select_parsed(&context, &call.invocation.source, &target, dead, targets)?;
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
        let (key, shown, result) = match action {
            Action::Get { scale } => {
                let result = scaled(value, scale);
                ("commands.attribute.value.get.success", value, result)
            }
            Action::BaseGet { scale } => {
                let result = scaled(base, scale);
                ("commands.attribute.base_value.get.success", base, result)
            }
            Action::BaseSet(new_base) => {
                holder.stored.ok_or_else(not_a_holder)?;
                let edit = edit(holder.entity, attribute, new_base);
                output.effect(&mut edits, edit);
                ("commands.attribute.base_value.set.success", new_base, 1)
            }
            Action::BaseReset => {
                holder.stored.ok_or_else(not_a_holder)?;
                let edit = edit(holder.entity, attribute, type_base);
                output.effect(&mut edits, edit);
                ("commands.attribute.base_value.reset.success", type_base, 1)
            }
        };
        output.success(
            call.invocation,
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
