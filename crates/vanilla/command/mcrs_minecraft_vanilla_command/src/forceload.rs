use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_command::CommandLevel;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult, Invocation};
use mcrs_minecraft_command_coordinate::{ColumnCoordinates, ColumnPosArgument};
use mcrs_minecraft_command_effects::{CommandOutput, Feedback, Input, NodeCall as Call};
use mcrs_minecraft_engine_column_lifecycle::{ColumnLoading, ColumnTicket};
use mcrs_minecraft_engine_player_state::MAX_XZ_BLOCKS;
use mcrs_minecraft_text::{IntoText, Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNodesExt};
use mcrs_voxel::{ColumnPos, SectionPos};
use std::collections::BTreeSet;

#[derive(Resource, Debug, Default)]
pub(crate) struct ForcedColumns(BTreeSet<ForcedKey>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct ForcedKey {
    z: i32,
    x: u32,
}

impl From<ColumnPos> for ForcedKey {
    fn from(column: ColumnPos) -> Self {
        Self {
            z: column.z,
            x: column.x.cast_unsigned(),
        }
    }
}

impl From<ForcedKey> for ColumnPos {
    fn from(key: ForcedKey) -> Self {
        ColumnPos::new(key.x.cast_signed(), key.z)
    }
}

impl ForcedColumns {
    pub(crate) fn insert(&mut self, column: ColumnPos) -> bool {
        self.0.insert(column.into())
    }

    pub(crate) fn remove(&mut self, column: ColumnPos) -> bool {
        self.0.remove(&column.into())
    }

    #[must_use]
    pub(crate) fn contains(&self, column: ColumnPos) -> bool {
        self.0.contains(&column.into())
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = ColumnPos> + '_ {
        self.0.iter().map(|&key| key.into())
    }

    pub(crate) fn take(&mut self) -> impl Iterator<Item = ColumnPos> + use<> {
        std::mem::take(&mut self.0).into_iter().map(ColumnPos::from)
    }

    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

const MAX_COLUMNS: i32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnRange {
    min: ColumnPos,
    max: ColumnPos,
}

impl ColumnRange {
    pub(crate) fn new(from: [i32; 2], to: [i32; 2]) -> Result<Self, CommandFailure> {
        let [x1, z1] = from;
        let [x2, z2] = to;
        let (min_x, max_x, min_z, max_z) = (x1.min(x2), x1.max(x2), z1.min(z2), z1.max(z2));
        if min_x < -MAX_XZ_BLOCKS
            || min_z < -MAX_XZ_BLOCKS
            || max_x >= MAX_XZ_BLOCKS
            || max_z >= MAX_XZ_BLOCKS
        {
            return Err(CommandFailure::translate("argument.pos.outofworld", vec![]));
        }
        let column = |x: i32, z: i32| ColumnPos::new(x >> SectionPos::BITS, z >> SectionPos::BITS);
        Ok(Self {
            min: column(min_x, min_z),
            max: column(max_x, max_z),
        })
    }

    pub(crate) fn count(self) -> i64 {
        (i64::from(self.max.x) - i64::from(self.min.x) + 1)
            * (i64::from(self.max.z) - i64::from(self.min.z) + 1)
    }

    pub(crate) fn check(self) -> Result<(), CommandFailure> {
        let count = self.count();
        if count > i64::from(MAX_COLUMNS) {
            let count = i32::try_from(count).unwrap_or(i32::MAX);
            return Err(CommandFailure::translate(
                "commands.forceload.toobig",
                vec![MAX_COLUMNS.into(), count.into()],
            ));
        }
        Ok(())
    }

    fn columns(self) -> impl Iterator<Item = ColumnPos> {
        (self.min.x..=self.max.x)
            .flat_map(move |x| (self.min.z..=self.max.z).map(move |z| ColumnPos::new(x, z)))
    }
}

fn chunk_text(column: ColumnPos) -> TranslateArg {
    TranslateArg::Text(format!("[{}, {}]", column.x, column.z).into_text())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Add,
    Remove,
}

struct RangeChange {
    change: Change,
    from: ColumnCoordinates,
    to: Option<ColumnCoordinates>,
}

impl Input for RangeChange {
    type At<'a> = RangeChange;
}

impl RangeChange {
    fn new(change: Change, from: ColumnCoordinates) -> Self {
        Self {
            change,
            from,
            to: None,
        }
    }
}

struct ColumnQuery {
    at: ColumnCoordinates,
}

impl Input for ColumnQuery {
    type At<'a> = ColumnQuery;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("forceload", |forceload| {
        let mut forceload = forceload.requires(CommandLevel::Gamemasters);
        forceload
            .literal("add")
            .arg("from", ColumnPosArgument)
            .runs_with(change_columns, |(from,), _| {
                RangeChange::new(Change::Add, from)
            })
            .arg("to", ColumnPosArgument)
            .runs_with(change_columns, |(from, to), _| RangeChange {
                to: Some(to),
                ..RangeChange::new(Change::Add, from)
            });
        let mut remove = forceload.literal("remove");
        remove
            .arg("from", ColumnPosArgument)
            .runs_with(change_columns, |(from,), _| {
                RangeChange::new(Change::Remove, from)
            })
            .arg("to", ColumnPosArgument)
            .runs_with(change_columns, |(from, to), _| RangeChange {
                to: Some(to),
                ..RangeChange::new(Change::Remove, from)
            });
        remove.literal("all").runs(remove_all);
        forceload
            .literal("query")
            .runs(list_columns)
            .arg("pos", ColumnPosArgument)
            .runs_with(query_column, |(at,), _| ColumnQuery { at });
    });
}

struct Site {
    position: DVec3,
    dimension: TranslateArg,
}

fn site(context: &VanillaContext, invocation: &Invocation) -> Result<Site, CommandFailure> {
    let source = context.source(&invocation.source)?;
    let dimension = TranslateArg::Text(
        context
            .targets()
            .dimensions
            .index_of(invocation.source.dimension)
            .and_then(|index| context.targets().dimensions.get(index))
            .map(|entry| entry.key.location().to_string())
            .unwrap_or_default()
            .into_text(),
    );
    Ok(Site {
        position: source.position,
        dimension,
    })
}

fn remove_all(
    call: Call,
    context: VanillaContext,
    mut forced: ResMut<ForcedColumns>,
    loading: Query<(), With<ColumnLoading>>,
    mut tickets: MessageWriter<ColumnTicket>,
    mut output: CommandOutput,
) -> CommandResult {
    let Site { dimension, .. } = site(&context, call.invocation)?;
    loading.single().map_err(|_| CommandFailure::failed())?;
    tickets.write_batch(forced.take().map(ColumnTicket::Lower));
    output.success(
        call.invocation,
        Text::translate_args("commands.forceload.removed.all", vec![dimension]),
        Feedback::SourceAndOperators,
    );
    Ok(0)
}

fn query_column(
    call: Call<ColumnQuery>,
    context: VanillaContext,
    forced: Res<ForcedColumns>,
    mut output: CommandOutput,
) -> CommandResult {
    let Site {
        position,
        dimension,
    } = site(&context, call.invocation)?;
    let [x, z] = call.input.at.block(position);
    let column = ColumnRange::new([x, z], [x, z])?.min;
    let args = vec![chunk_text(column), dimension];
    if !forced.contains(column) {
        return Err(CommandFailure::translate(
            "commands.forceload.query.failure",
            args,
        ));
    }
    output.success(
        call.invocation,
        Text::translate_args("commands.forceload.query.success", args),
        Feedback::Source,
    );
    Ok(1)
}

fn list_columns(
    call: Call,
    context: VanillaContext,
    forced: Res<ForcedColumns>,
    mut output: CommandOutput,
) -> CommandResult {
    let Site { dimension, .. } = site(&context, call.invocation)?;
    let (message, count) = list_message(&forced, dimension);
    output.success(call.invocation, message, Feedback::Source);
    Ok(count)
}

fn change_columns(
    call: Call<RangeChange>,
    context: VanillaContext,
    mut forced: ResMut<ForcedColumns>,
    loading: Query<(), With<ColumnLoading>>,
    mut tickets: MessageWriter<ColumnTicket>,
    mut output: CommandOutput,
) -> CommandResult {
    let Site {
        position,
        dimension,
    } = site(&context, call.invocation)?;
    let RangeChange { change, from, to } = call.input;
    let from = from.block(position);
    let to = to.map_or(from, |to| to.block(position));
    let range = ColumnRange::new(from, to)?;
    range.check()?;
    loading.single().map_err(|_| CommandFailure::failed())?;
    let (changed, last) = change_range(&mut forced, &mut tickets, range, change);
    let message = range_message(change, changed, last, range, dimension)?;
    output.success(call.invocation, message, Feedback::SourceAndOperators);
    Ok(changed)
}

fn list_message(forced: &ForcedColumns, dimension: TranslateArg) -> (Text, i32) {
    let count = i32::try_from(forced.len()).unwrap_or(i32::MAX);
    let list = forced
        .iter()
        .map(|column| format!("[{}, {}]", column.x, column.z))
        .collect::<Vec<String>>()
        .join(", ");
    let message = match count {
        0 => Text::translate_args("commands.forceload.added.none", vec![dimension]),
        1 => Text::translate_args(
            "commands.forceload.list.single",
            vec![dimension, TranslateArg::Text(list.into_text())],
        ),
        _ => Text::translate_args(
            "commands.forceload.list.multiple",
            vec![
                count.into(),
                dimension,
                TranslateArg::Text(list.into_text()),
            ],
        ),
    };
    (message, count)
}

fn change_range(
    forced: &mut ForcedColumns,
    tickets: &mut MessageWriter<ColumnTicket>,
    range: ColumnRange,
    change: Change,
) -> (i32, ColumnPos) {
    let mut changed: i32 = 0;
    let mut last = range.min;
    for column in range.columns() {
        let marked = match change {
            Change::Add => forced.insert(column),
            Change::Remove => forced.remove(column),
        };
        if !marked {
            continue;
        }
        tickets.write(match change {
            Change::Add => ColumnTicket::Raise(column),
            Change::Remove => ColumnTicket::Lower(column),
        });
        changed = changed.saturating_add(1);
        last = column;
    }
    (changed, last)
}

fn range_message(
    change: Change,
    changed: i32,
    last: ColumnPos,
    range: ColumnRange,
    dimension: TranslateArg,
) -> Result<Text, CommandFailure> {
    let (single, multiple, failure) = match change {
        Change::Add => (
            "commands.forceload.added.single",
            "commands.forceload.added.multiple",
            "commands.forceload.added.failure",
        ),
        Change::Remove => (
            "commands.forceload.removed.single",
            "commands.forceload.removed.multiple",
            "commands.forceload.removed.failure",
        ),
    };
    Ok(match changed {
        0 => return Err(CommandFailure::translate(failure, vec![])),
        1 => Text::translate_args(single, vec![chunk_text(last), dimension]),
        _ => Text::translate_args(
            multiple,
            vec![
                changed.into(),
                dimension,
                chunk_text(range.min),
                chunk_text(range.max),
            ],
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_of_more_than_256_columns_is_too_big() {
        let fits = ColumnRange::new([0, 0], [255, 255]).expect("inside the world");
        assert_eq!((fits.count(), fits.check()), (256, Ok(())));
        let over = ColumnRange::new([256, 255], [0, 0]).expect("inside the world");
        assert_eq!(
            over.check(),
            Err(CommandFailure::translate(
                "commands.forceload.toobig",
                vec![256.into(), 272.into()]
            ))
        );
        let negative = ColumnRange::new([-16, 0], [15, 0]).expect("inside the world");
        assert_eq!(negative.columns().count(), 2);
    }

    #[test]
    fn the_columns_list_by_z_then_by_the_unsigned_x() {
        let mut forced = ForcedColumns::default();
        for (x, z) in [(0, 0), (-1, 0), (5, -1), (0, 1)] {
            forced.insert(ColumnPos::new(x, z));
        }
        let listed: Vec<(i32, i32)> = forced.iter().map(|column| (column.x, column.z)).collect();
        assert_eq!(listed, [(5, -1), (0, 0), (-1, 0), (0, 1)]);
    }
}
