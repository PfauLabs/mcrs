use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::DoubleArgument;
use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument_vanilla::{
    EntityArgument, NbtPathArgument, NbtPathValue, VanillaArgument,
};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_coordinate::{BlockPosArgument, block_floor};
use mcrs_minecraft_command_effects::{Call, CommandOutput, CommandRegistrar, Feedback};
use mcrs_minecraft_engine_shared::CaptureCause;
use mcrs_minecraft_engine_shared::PersistedError;
use mcrs_minecraft_engine_shared::PersistedRegistry;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_path::Number;
use mcrs_minecraft_snbt::{java_double, text_form};
use mcrs_minecraft_text::{IntoText, Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::BodyView;
use mcrs_minecraft_vanilla_command_set::DimensionView;
use mcrs_minecraft_vanilla_command_set::EntityView;
use mcrs_minecraft_vanilla_command_set::{DeadPlayers, SelectionBuffers, select};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Entity,
    Block,
}

#[derive(Clone, Copy)]
pub(crate) struct Arguments<T> {
    target: ArgumentHandle<T>,
    path: ArgumentHandle<NbtPathArgument>,
    scale: ArgumentHandle<DoubleArgument>,
}

#[derive(Clone, Copy)]
pub(crate) struct DataCommand {
    entity: Arguments<EntityArgument>,
    block: Arguments<BlockPosArgument>,
}

pub(crate) enum Holder {
    Entity(Text),
    Block([i32; 3]),
}

struct Found {
    holder: Holder,
    data: NbtCompound,
    path: Option<NbtPathValue>,
    scale: Option<f64>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Form>,
) -> Result<DataCommand, BuildError> {
    let data = registrar
        .literal(NodeId::ROOT, "data")
        .requires(PermissionCheck::Require(CommandLevel::Gamemasters))
        .id()?;
    let get = registrar.literal(data, "get").id()?;
    let entity = registrar.literal(get, "entity").id()?;
    let entity = arguments(registrar, entity, EntityArgument::ONE_ENTITY, Form::Entity)?;
    let block = registrar.literal(get, "block").id()?;
    let block = arguments(registrar, block, BlockPosArgument, Form::Block)?;
    Ok(DataCommand { entity, block })
}

fn arguments<T: Copy + Into<VanillaArgument>>(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Form>,
    parent: NodeId,
    argument: T,
    form: Form,
) -> Result<Arguments<T>, BuildError> {
    let target = registrar.arg(parent, "target", argument).runs(form).id()?;
    let path = registrar
        .arg(target.node(), "path", NbtPathArgument)
        .runs(form)
        .id()?;
    let scale = registrar
        .arg(path.node(), "scale", DoubleArgument::ANY)
        .runs(form)
        .id()?;
    Ok(Arguments {
        target,
        path,
        scale,
    })
}

pub(crate) fn run(
    In(call): In<Call<Form, DataCommand>>,
    context: VanillaContext,
    dimension: DimensionView,
    mut found: Local<SelectionBuffers>,
    mut access: ParamSet<(&World, CommandOutput)>,
) -> CommandResult {
    let Found {
        holder,
        data,
        path,
        scale,
    } = match call.branch {
        Form::Entity => find_entity(&call, &context, &mut found, access.p0())?,
        Form::Block => find_block(&call, &context, &dimension)?,
    };
    let invocation = &call.invocation;
    let data = NbtTag::Compound(data);
    let mut output = access.p1();
    let Some(path) = path else {
        output.success(invocation, holder.query(&data), Feedback::Source);
        return Ok(1);
    };
    let value = single_value(&data, &path)?;
    let Some(scale) = scale else {
        output.success(invocation, holder.query(&value), Feedback::Source);
        return Ok(result_of(&value));
    };
    let number = Number::of(&value).ok_or_else(|| {
        CommandFailure::translate("commands.data.get.invalid", vec![path.text.clone().into()])
    })?;
    let result = floor_to_int(number.to_f64() * scale);
    output.success(
        invocation,
        holder.get(path.text, scale_text(scale), result),
        Feedback::Source,
    );
    Ok(result)
}

fn find_entity(
    call: &Call<Form, DataCommand>,
    context: &VanillaContext,
    found: &mut SelectionBuffers,
    world: &World,
) -> Result<Found, CommandFailure> {
    let arguments = call.command.entity;
    found.with(|targets| {
        select(
            context,
            &call.invocation,
            arguments.target,
            DeadPlayers::Select,
            targets,
        )?;
        let target = targets
            .first()
            .ok_or_else(|| CommandFailure::translate("argument.entity.notfound.entity", vec![]))?;
        let path = context.opt(&call.invocation, arguments.path)?;
        let scale = context.opt(&call.invocation, arguments.scale)?;
        let data = match target {
            EntityView::Player(player) => {
                player_data(world, player.entity.ok_or_else(CommandFailure::failed)?)?
            }
            EntityView::Body { view, .. } => body_data(view),
        };
        Ok(Found {
            holder: Holder::Entity(target.display_name()),
            data,
            path,
            scale,
        })
    })
}

fn find_block(
    call: &Call<Form, DataCommand>,
    context: &VanillaContext,
    dimension: &DimensionView,
) -> Result<Found, CommandFailure> {
    let source = context.source(&call.invocation.source)?;
    let pos = block_floor(
        context
            .arg(&call.invocation, call.command.block.target)?
            .position(source.position, source.anchor_position(), source.look()),
    );
    dimension.readable(pos)?;
    let entry = dimension
        .block_entity(pos)
        .ok_or_else(|| CommandFailure::translate("commands.data.block.invalid", vec![]))?;
    let data = saved_data(entry).map_err(|error| {
        tracing::error!("the data of a block entity was not captured: {error}");
        CommandFailure::failed()
    })?;
    Ok(Found {
        holder: Holder::Block(pos),
        data,
        path: context.opt(&call.invocation, call.command.block.path)?,
        scale: context.opt(&call.invocation, call.command.block.scale)?,
    })
}

impl Holder {
    fn query(self, data: &NbtTag) -> Text {
        let data = text_form(data).into_text();
        match self {
            Self::Entity(name) => Text::translate("commands.data.entity.query", vec![name, data]),
            Self::Block([x, y, z]) => Text::translate_args(
                "commands.data.block.query",
                vec![x.into(), y.into(), z.into(), TranslateArg::Text(data)],
            ),
        }
    }

    fn get(self, path: String, scale: String, result: i32) -> Text {
        match self {
            Self::Entity(name) => Text::translate_args(
                "commands.data.entity.get",
                vec![
                    path.into(),
                    TranslateArg::Text(name),
                    scale.into(),
                    result.into(),
                ],
            ),
            Self::Block([x, y, z]) => Text::translate_args(
                "commands.data.block.get",
                vec![
                    path.into(),
                    x.into(),
                    y.into(),
                    z.into(),
                    scale.into(),
                    result.into(),
                ],
            ),
        }
    }
}

fn player_data(world: &World, player: Entity) -> Result<NbtCompound, CommandFailure> {
    let mut data = world
        .get_resource::<PersistedRegistry>()
        .ok_or(PersistedError::NoRegistry)
        .and_then(|registry| registry.capture_file(world, player, CaptureCause::Autosave))
        .map_err(|error| {
            tracing::error!("the data of a player was not captured: {error}");
            CommandFailure::failed()
        })?
        .into_compound();
    if let Some(item) = selected_item(&data) {
        data.put_component("SelectedItem", item);
    }
    Ok(data)
}

fn selected_item(data: &NbtCompound) -> Option<NbtCompound> {
    let slot = data.get_int("SelectedItemSlot")?;
    let mut item = data
        .get_list("Inventory")?
        .iter()
        .find_map(|entry| match entry {
            NbtTag::Compound(entry) if entry.get_byte("Slot").map(i32::from) == Some(slot) => {
                Some(entry.clone())
            }
            _ => None,
        })?;
    item.child_tags.retain(|(key, _)| key != "Slot");
    Some(item)
}

fn body_data(view: BodyView<'_>) -> NbtCompound {
    let position = view.position();
    let look = view.look();
    let mut data = NbtCompound::new();
    data.put_list(
        "Pos",
        vec![
            NbtTag::Double(position.x),
            NbtTag::Double(position.y),
            NbtTag::Double(position.z),
        ],
    );
    data.put_list(
        "Rotation",
        vec![NbtTag::Float(look.yaw), NbtTag::Float(look.pitch)],
    );
    if let Some(health) = view.health {
        data.put_float("Health", health.health);
    }
    data
}

fn single_value(data: &NbtTag, path: &NbtPathValue) -> Result<NbtTag, CommandFailure> {
    let mut selected = Vec::new();
    path.path
        .try_select(data, &mut selected)
        .map_err(|nothing| {
            let text = path.text.get(..nothing.end).unwrap_or(&path.text);
            CommandFailure::translate(
                "arguments.nbtpath.nothing_found",
                vec![text.to_owned().into()],
            )
        })?;
    let mut selected = selected.into_iter();
    match (selected.next(), selected.next()) {
        (Some(value), None) => Ok(value.into_owned()),
        _ => Err(CommandFailure::translate(
            "commands.data.get.multiple",
            vec![],
        )),
    }
}

fn result_of(value: &NbtTag) -> i32 {
    if let Some(number) = Number::of(value) {
        return floor_to_int(number.to_f64());
    }
    let count = match value {
        NbtTag::ByteArray(elements) => elements.len(),
        NbtTag::IntArray(elements) => elements.len(),
        NbtTag::LongArray(elements) => elements.len(),
        NbtTag::List(elements) => elements.len(),
        NbtTag::Compound(compound) => compound.child_tags.len(),
        NbtTag::String(text) => text.encode_utf16().count(),
        _ => 0,
    };
    i32::try_from(count).unwrap_or(i32::MAX)
}

fn floor_to_int(value: f64) -> i32 {
    value.floor() as i32
}

pub(crate) fn saved_data(
    entry: &GeneratedBlockEntity,
) -> Result<NbtCompound, mcrs_minecraft_nbt::Error> {
    let mut compound = mcrs_minecraft_nbt_serde::to_nbt_compound(entry)?;
    if compound.get("components").is_none() {
        compound.put_component("components", NbtCompound::new());
    }
    Ok(compound)
}

const SHOWN_DECIMALS: usize = 2;

pub(crate) fn scale_text(scale: f64) -> String {
    let printed = java_double(scale);
    let (sign, magnitude) = match printed.strip_prefix('-') {
        Some(magnitude) => ("-", magnitude),
        None => ("", printed.as_str()),
    };
    let Some(Decimal { digits, kept }) = Decimal::read(magnitude) else {
        return printed;
    };
    let (kept, next) = match usize::try_from(kept) {
        Ok(kept) => (kept, digits.get(kept).copied()),
        Err(_) => (0, None),
    };
    let mut places: Vec<u8> = (0..kept)
        .rev()
        .map(|index| digits.get(index).copied().unwrap_or(0))
        .collect();
    if next.is_some_and(|digit| digit >= 5) {
        round_up(&mut places);
    }
    places.resize(places.len().max(SHOWN_DECIMALS + 1), 0);
    while places.len() > SHOWN_DECIMALS + 1 && places.last() == Some(&0) {
        places.pop();
    }
    let mut text = String::from(sign);
    for (place, digit) in places.iter().enumerate().rev() {
        text.push(char::from(b'0' + digit));
        if place == SHOWN_DECIMALS {
            text.push('.');
        }
    }
    text
}

struct Decimal {
    digits: Vec<u8>,
    kept: isize,
}

impl Decimal {
    fn read(text: &str) -> Option<Decimal> {
        let (mantissa, exponent) = match text.split_once('E') {
            Some((mantissa, exponent)) => (mantissa, exponent.parse::<isize>().ok()?),
            None => (text, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = whole
            .bytes()
            .chain(fraction.bytes())
            .map(|byte| byte.is_ascii_digit().then(|| byte - b'0'))
            .collect::<Option<Vec<u8>>>()?;
        let kept = isize::try_from(whole.len())
            .ok()?
            .checked_add(exponent)?
            .checked_add(SHOWN_DECIMALS as isize)?;
        Some(Decimal { digits, kept })
    }
}

fn round_up(places: &mut Vec<u8>) {
    let carried_out = places.iter_mut().all(|digit| {
        if *digit < 9 {
            *digit += 1;
            false
        } else {
            *digit = 0;
            true
        }
    });
    if carried_out {
        places.push(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_text_rounds_the_printed_decimal_half_away_from_zero() {
        let cases = [
            (10.0, "10.00"),
            (0.125, "0.13"),
            (1.005, "1.01"),
            (2.675, "2.68"),
            (1.115, "1.12"),
            (0.005, "0.01"),
            (-0.005, "-0.01"),
            (-0.004, "-0.00"),
            (-0.0, "-0.00"),
            (1_234_567.891, "1234567.89"),
            (10_000_000_000.0, "10000000000.00"),
            (0.999, "1.00"),
            (1.0E-5, "0.00"),
            (-1.0E-5, "-0.00"),
            (9.5E-4, "0.00"),
            (9.995, "10.00"),
            (99.995, "100.00"),
            (-99.995, "-100.00"),
            (-0.999, "-1.00"),
            (999.999, "1000.00"),
            (1.5E7, "15000000.00"),
        ];
        for (scale, text) in cases {
            assert_eq!(scale_text(scale), text, "{scale}");
        }
    }
}
