use std::collections::BTreeSet;
use std::mem;
use std::time::Instant;

use crate::start_list::StartListWriter;
use crate::sub_app_builder::{DimSpawnRequest, FirstWrites};
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::system::{Commands, IntoSystem, Query, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{IoTaskPool, Task};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{RunningDimensions, WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::{
    DimensionAction, DimensionAnswer, DimensionError, DimensionOrder, DimensionOrders,
    DimensionOutcome, DimensionStorage, DimensionTemplate, FirstStart, GeneratorTypes, OpenAtStart,
    StartList, StoppedFiles, WorldFiles,
};
use mcrs_minecraft_engine_shared::SavedSpawn;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::{CurrentRegistries, Resolver};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{
    Autosave, DeletionError, DimensionDeletion, LevelDat, RespawnData, SaveError, StartDimension,
    StartListChange, WorldGenSettings, empty_deleted_dimensions,
};
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_voxel::BlockPos;
use tracing::{error, warn};

use crate::dim::DimSubAppHandle;
use crate::dim_cells::{ClosingDimensions, DimCells, EndedClose};
use crate::dim_opening::{
    AskedOpening, OPENING_BUDGET, Opening, OpeningProgress, StartError, StartFailures,
    dimension_pool, wait_for, write_first_files,
};
use crate::dimension_door::{ClosedDoor, DimensionDoors};
use crate::folder_claims::{Claimed, FolderAccess, FolderClaims, TakenLock};
use crate::resolve_dimension::{
    AskedDimension, DimensionSources, OpeningAsk, ResolvedDimension, WorldFolder, WorldValues,
    check_storage, dimension_folder,
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CallingDimension {
    key: ResourceKeyBuf<Dimension>,
    label: Entity,
}

enum Caller {
    Start(Autosave),
    Host,
    Dimension(CallingDimension),
}

struct CalledOrder {
    caller: Caller,
    order: DimensionOrder,
}

struct Order {
    called: CalledOrder,
    step: OrderStep,
}

impl From<CalledOrder> for Order {
    fn from(called: CalledOrder) -> Self {
        Self {
            called,
            step: OrderStep::Waiting,
        }
    }
}

enum OrderStep {
    Waiting,
    Reading(Task<Result<DimensionOutcome, DimensionError>>),
    Resolving(Task<Result<ResolvedDimension, DimensionError>>),
    Claiming(Box<ResolvedDimension>),
    Locking(
        Box<ResolvedDimension>,
        Task<Result<Vec<TakenLock>, SaveError>>,
    ),
    AwaitingFlush(Box<ResolvedDimension>),
    Opening(DimensionOutcome, Opening),
    Saving(Entity),
    Evicting(Entity),
    Closing(Entity),
    CheckingDeletion(
        Option<Entity>,
        Task<Result<DimensionDeletion, DeletionError>>,
    ),
    Unlisting(
        Option<Entity>,
        DimensionDeletion,
        Task<Result<(), SaveError>>,
    ),
    ClosingDeleted(Entity, DimensionDeletion),
    Answered(Result<DimensionOutcome, DimensionError>),
}

impl OrderStep {
    fn written(written: bool) -> Self {
        Self::Answered(if written {
            Ok(DimensionOutcome::Done)
        } else {
            Err(DimensionError::NotWritten)
        })
    }

    fn settled(self, written: Option<bool>, next_tick: NextTick) -> Self {
        match (written, next_tick) {
            (Some(written), _) => Self::written(written),
            (None, NextTick::Comes) => self,
            (None, NextTick::DoesNotCome) => Self::written(false),
        }
    }
}

fn take_answered(
    list: &mut Vec<Order>,
) -> impl Iterator<Item = (CalledOrder, Result<DimensionOutcome, DimensionError>)> {
    list.extract_if(.., |order| matches!(order.step, OrderStep::Answered(_)))
        .filter_map(|Order { called, step }| match step {
            OrderStep::Answered(result) => Some((called, result)),
            _ => None,
        })
}

#[derive(Resource, Default)]
pub(crate) struct Orders {
    list: Vec<Order>,
    can_start: bool,
    logged_differences: BTreeSet<String>,
}

impl Orders {
    pub(crate) fn retry(&mut self) {
        self.can_start = true;
    }

    fn call(&mut self, called: impl IntoIterator<Item = CalledOrder>) {
        self.list.extend(called.into_iter().map(Order::from));
        self.can_start = true;
    }

    fn call_host(&mut self, called: impl IntoIterator<Item = DimensionOrder>) {
        self.call(called.into_iter().map(|order| CalledOrder {
            caller: Caller::Host,
            order,
        }));
    }

    fn call_before_waiting(&mut self, called: impl IntoIterator<Item = CalledOrder>) {
        let (waiting, started): (Vec<_>, _) = mem::take(&mut self.list)
            .into_iter()
            .partition(|order| matches!(order.step, OrderStep::Waiting));
        self.list = started;
        self.call(called);
        self.list.extend(waiting);
    }

    fn has_start_order(&self, at: impl Fn(&OrderStep) -> bool) -> bool {
        self.list
            .iter()
            .any(|order| matches!(order.called.caller, Caller::Start(_)) && at(&order.step))
    }
}

pub(crate) fn call_orders(host: &mut World, called: Vec<(Entity, Vec<DimensionOrder>)>) {
    if called.is_empty() {
        return;
    }
    let Some(cells) = host.get_resource::<DimCells>() else {
        return;
    };
    let mut called: Vec<_> = called
        .into_iter()
        .filter_map(|(label, orders)| {
            let key = cells.key(label)?.clone();
            Some((CallingDimension { key, label }, orders))
        })
        .collect();
    called.sort_by(|(left, _), (right, _)| left.cmp(right));
    if let Some(mut list) = host.get_resource_mut::<Orders>() {
        list.call(called.into_iter().flat_map(|(caller, orders)| {
            orders.into_iter().map(move |order| CalledOrder {
                caller: Caller::Dimension(caller.clone()),
                order,
            })
        }));
    }
}

#[derive(SystemParam)]
pub(crate) struct DimensionHost<'w, 's> {
    running: Res<'w, RunningDimensions>,
    registries: Option<Res<'w, CurrentRegistries>>,
    generators: Option<Res<'w, GeneratorTypes>>,
    start_list: Option<Res<'w, StartList>>,
    source: Option<Res<'w, WorldSource>>,
    save: Option<Res<'w, WorldSave>>,
    first_start: Option<Res<'w, FirstStart>>,
    seed: Option<Res<'w, WorldSeed>>,
    structures: Option<Res<'w, StructureGeneration>>,
    doors: DimensionDoors<'w, 's>,
    settings: Query<'w, 's, (&'static DimensionStorage, &'static Autosave)>,
    closing: Res<'w, ClosingDimensions>,
}

pub(crate) fn orders_go_on(cells: Res<DimCells>) -> bool {
    !cells.saves_last()
}

pub(crate) fn orders_can_start(orders: Res<Orders>, host: Res<DimensionOrders>) -> bool {
    orders.can_start || !host.0.is_empty()
}

pub(crate) fn orders_run(orders: Res<Orders>, cells: Res<DimCells>) -> bool {
    cells.any_close_ended()
        || orders
            .list
            .iter()
            .any(|order| !matches!(order.step, OrderStep::Waiting | OrderStep::Opening(..)))
}

fn warn_of_other_recipes(
    logged: &mut BTreeSet<String>,
    CalledOrder { caller, order }: &CalledOrder,
    resolved: &ResolvedDimension,
) {
    let key = &order.key;
    if let (Caller::Start(_), Some(source)) = (caller, resolved.unused_source) {
        warn!(
            dimension = %key,
            unused_source = %source,
            "the dimension opens from its dimension.dat; another source has a recipe for it, and that recipe is not used"
        );
    }
    if let DimensionOutcome::LoadedOther(field) = resolved.outcome {
        let generator = resolved.recipe.generator.location();
        if logged.insert(generator.to_owned()) {
            warn!(
                dimension = %key,
                generator,
                ?field,
                "the saved recipe differs from the template; the dimension opens with the saved recipe"
            );
        }
    }
}

fn answer(
    host: &mut World,
    CalledOrder { caller, order }: CalledOrder,
    result: Result<DimensionOutcome, DimensionError>,
) {
    let caller = match caller {
        Caller::Start(_) => {
            if let Err(error) = result
                && let Some(mut failures) = host.get_resource_mut::<StartFailures>()
            {
                failures.add(order.key, error);
            }
            return;
        }
        Caller::Host => None,
        Caller::Dimension(caller) => Some(caller.label),
    };
    if let Err(error) = &result {
        error!(dimension = %order.key, %error, "an order for a dimension failed");
    }
    let answer = DimensionAnswer {
        request: order.request,
        key: order.key,
        result,
    };
    match caller {
        None => answer.deliver(host),
        Some(label) => {
            if let Some(mut cells) = host.get_resource_mut::<DimCells>() {
                cells.deliver_dimension_answer(label, answer);
            }
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct HostOrders<'w, 's> {
    cells: ResMut<'w, DimCells>,
    commands: Commands<'w, 's>,
    start_list: ResMut<'w, StartListWriter>,
}

pub(crate) fn start_orders(
    dimensions: DimensionHost,
    mut orders: ResMut<Orders>,
    mut called: ResMut<DimensionOrders>,
    deleted: Res<DeletedFolder>,
    mut host: HostOrders,
) {
    orders.call_host(called.0.drain(..));
    orders.can_start = false;
    let closing = dimensions.closing.0.iter();
    let closing: Vec<_> = closing
        .filter_map(|&label| host.cells.key(label))
        .chain(host.cells.closing_keys())
        .cloned()
        .collect();
    let mut blocked: BTreeSet<_> = closing.iter().collect();
    for Order { called, step } in &mut orders.list {
        let called = &*called;
        let key = &called.order.key;
        if matches!(step, OrderStep::Waiting)
            && !blocked.contains(key)
            && dimensions.can_start(called, &deleted)
        {
            *step = dimensions
                .carry_out(called, &mut host)
                .unwrap_or_else(|error| OrderStep::Answered(Err(error)));
        }
        if !matches!(step, OrderStep::Answered(_)) {
            blocked.insert(key);
        }
    }
    for (called, result) in take_answered(&mut orders.list) {
        host.commands
            .queue(move |world: &mut World| answer(world, called, result));
    }
}

pub(crate) fn advance_orders(
    mut orders: ResMut<Orders>,
    mut opening: OpeningOrders,
    doors: DimensionDoors,
    mut cells: ResMut<DimCells>,
    mut commands: Commands,
) {
    let ended = cells.take_ended_closes();
    let Orders {
        list,
        can_start,
        logged_differences,
    } = &mut *orders;
    *can_start |= !ended.is_empty();
    let mut folders = FolderTurn::Free;
    for Order { called, step } in list.iter_mut() {
        let key = &called.order.key;
        *step = match mem::replace(step, OrderStep::Waiting) {
            step @ (OrderStep::Waiting | OrderStep::Opening(..) | OrderStep::Answered(_)) => step,
            OrderStep::Reading(mut task) => {
                check_ready(&mut task).map_or_else(|| OrderStep::Reading(task), OrderStep::Answered)
            }
            OrderStep::Resolving(mut task) => match check_ready(&mut task) {
                None => OrderStep::Resolving(task),
                Some(Err(error)) => OrderStep::Answered(Err(error)),
                Some(Ok(resolved)) => {
                    warn_of_other_recipes(logged_differences, called, &resolved);
                    opening.claim_folder(key, Box::new(resolved), folders)
                }
            },
            OrderStep::Claiming(resolved) => opening.claim_folder(key, resolved, folders),
            OrderStep::Locking(resolved, mut task) => match check_ready(&mut task) {
                None => OrderStep::Locking(resolved, task),
                Some(Ok(taken)) => {
                    opening.claims.hold(taken);
                    opening.open(key, resolved)
                }
                Some(Err(error)) => {
                    opening.claims.release_failed(key);
                    OrderStep::Answered(Err(error.into()))
                }
            },
            OrderStep::AwaitingFlush(resolved) => opening.open(key, resolved),
            OrderStep::Saving(label) => match cells.saved(label) {
                None => OrderStep::Saving(label),
                Some(written) => OrderStep::written(written),
            },
            OrderStep::Evicting(label) if !doors.is_occupied(label) => {
                OrderStep::Answered(Ok(DimensionOutcome::Done))
            }
            step @ OrderStep::Evicting(_) => step,
            OrderStep::Closing(label) => match ended.iter().find(|end| end.label == label) {
                None => OrderStep::Closing(label),
                Some(end) => OrderStep::written(end.written),
            },
            OrderStep::CheckingDeletion(open, mut task) => match check_ready(&mut task) {
                None => OrderStep::CheckingDeletion(open, task),
                Some(Err(error)) => OrderStep::Answered(Err(error.into())),
                Some(Ok(deletion)) => {
                    if let Some(damage) = deletion.damage() {
                        warn!(dimension = %key, error = %damage, "a damaged dimension is deleted");
                    }
                    if let Err(error) = open.map_or(Ok(()), |label| doors.check_close(label)) {
                        OrderStep::Answered(Err(error))
                    } else {
                        if let Some(label) = open {
                            doors.close(label, commands.reborrow());
                        }
                        let remove = StartListChange::Remove;
                        let update = opening.start_list.update(deletion.world(), key, remove);
                        let task = IoTaskPool::get().spawn(update.write());
                        OrderStep::Unlisting(open, deletion, task)
                    }
                }
            },
            OrderStep::Unlisting(open, deletion, mut task) => {
                match (check_ready(&mut task), open) {
                    (None, _) => OrderStep::Unlisting(open, deletion, task),
                    (Some(Ok(())), None) => run_deletion(deletion),
                    (Some(Ok(())), Some(label)) => {
                        commands.entity(label).try_remove::<DimSubAppHandle>();
                        OrderStep::ClosingDeleted(label, deletion)
                    }
                    (Some(Err(error)), _) => {
                        if let Some(label) = open
                            && doors.state(label) == Some(ClosedDoor::Closing)
                        {
                            commands.entity(label).try_remove::<ClosedDoor>();
                        }
                        OrderStep::Answered(Err(error.into()))
                    }
                }
            }
            step @ OrderStep::ClosingDeleted(label, _) if cells.holds_writes(label) => step,
            OrderStep::ClosingDeleted(_, deletion) => run_deletion(deletion),
        };
        if matches!(step, OrderStep::Resolving(_) | OrderStep::Claiming(_)) {
            folders = FolderTurn::EarlierCall;
        }
    }
    for (called, result) in take_answered(list) {
        commands.queue(move |world: &mut World| answer(world, called, result));
        *can_start = true;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FolderTurn {
    Free,
    EarlierCall,
}

fn run_deletion(deletion: DimensionDeletion) -> OrderStep {
    OrderStep::Reading(IoTaskPool::get().spawn(async move {
        deletion.run()?;
        Ok(DimensionOutcome::Done)
    }))
}

#[derive(SystemParam)]
pub(crate) struct OpeningOrders<'w> {
    claims: ResMut<'w, FolderClaims>,
    save: Option<Res<'w, WorldSave>>,
    start_list: ResMut<'w, StartListWriter>,
}

impl OpeningOrders<'_> {
    fn claim_folder(
        &mut self,
        key: &ResourceKeyBuf<Dimension>,
        resolved: Box<ResolvedDimension>,
        turn: FolderTurn,
    ) -> OrderStep {
        let Some(folder) = &resolved.folder else {
            return self.open(key, resolved);
        };
        if turn == FolderTurn::EarlierCall {
            return OrderStep::Claiming(resolved);
        }
        match self.claims.claim(key, folder) {
            Ok(Claimed::Locked) => self.open(key, resolved),
            Ok(Claimed::ToLock(folders)) => OrderStep::Locking(
                resolved,
                IoTaskPool::get().spawn(async move { folders.lock() }),
            ),
            Ok(Claimed::AfterAnotherLock) => OrderStep::Claiming(resolved),
            Err(error) => OrderStep::Answered(Err(error)),
        }
    }

    fn open(
        &mut self,
        key: &ResourceKeyBuf<Dimension>,
        resolved: Box<ResolvedDimension>,
    ) -> OrderStep {
        if let Some(folder) = &resolved.folder
            && self.claims.waits_for_close(folder)
        {
            return OrderStep::AwaitingFlush(resolved);
        }
        let ResolvedDimension {
            recipe,
            storage,
            autosave,
            new_file,
            start_change,
            outcome,
            ..
        } = *resolved;
        let start_list = self
            .save
            .as_ref()
            .zip(start_change)
            .map(|(save, change)| self.start_list.update(&save.0, key, change));
        let request = DimSpawnRequest {
            dimension: key.clone(),
            recipe,
            storage,
            autosave,
        };
        let first_writes = FirstWrites {
            dimension: new_file,
            start_list,
        };
        let asked = Box::new(AskedOpening {
            request,
            first_writes,
        });
        OrderStep::Opening(outcome, Opening::Asked(asked))
    }
}

#[derive(Resource, Default)]
pub(crate) enum DeletedFolder {
    #[default]
    BeforeStart,
    Waiting,
    Emptying(Task<()>),
    Emptied,
}

pub(crate) fn deleted_folder_empties(deleted: Res<DeletedFolder>) -> bool {
    matches!(*deleted, DeletedFolder::Emptying(_))
}

pub(crate) fn finish_deleted_folder(
    mut deleted: ResMut<DeletedFolder>,
    mut orders: ResMut<Orders>,
) {
    if let DeletedFolder::Emptying(emptying) = &mut *deleted
        && check_ready(emptying).is_some()
    {
        *deleted = DeletedFolder::Emptied;
        orders.retry();
    }
}

pub(crate) fn call_start_orders(
    start_list: Option<Res<StartList>>,
    mut orders: ResMut<Orders>,
    mut deleted: ResMut<DeletedFolder>,
) {
    *deleted = DeletedFolder::Waiting;
    let rows = start_list.iter().flat_map(|start_list| start_list.iter());
    orders.call_before_waiting(rows.map(|row| CalledOrder {
        caller: Caller::Start(row.autosave),
        order: DimensionOrder {
            request: Entity::PLACEHOLDER,
            key: row.key.clone(),
            action: DimensionAction::Open,
        },
    }));
}

pub(crate) fn deleted_folder_waits(
    deleted: Res<DeletedFolder>,
    first_start: Option<Res<FirstStart>>,
) -> bool {
    first_start.is_none() && matches!(*deleted, DeletedFolder::Waiting)
}

pub(crate) fn empty_deleted_folder(
    save: Option<Res<WorldSave>>,
    mut deleted: ResMut<DeletedFolder>,
) {
    *deleted = match save.map(|save| save.0.clone()) {
        Some(world) => DeletedFolder::Emptying(IoTaskPool::get().spawn(async move {
            if let Err(error) = empty_deleted_dimensions(&world) {
                warn!(%error, "the folder of the deleted dimensions is not empty");
            }
        })),
        None => DeletedFolder::Emptied,
    };
}

pub fn open_dimensions(app: &mut App) -> Result<(), StartError> {
    let host = app.world_mut();
    let saves_last = host
        .get_resource::<DimCells>()
        .is_some_and(DimCells::saves_last);
    let started = if saves_last {
        Ok(())
    } else {
        advance_openings(host);
        StartFailures::check(host).and_then(|()| advance_first_start(host))
    };
    if started.is_err() {
        settle_orders(host, NextTick::DoesNotCome);
    } else if saves_last {
        settle_orders(host, NextTick::Comes);
    }
    started
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NextTick {
    Comes,
    DoesNotCome,
}

fn settle_orders(host: &mut World, next_tick: NextTick) {
    let called = host
        .get_resource_mut::<DimensionOrders>()
        .map(|mut called| mem::take(&mut called.0));
    let Some(mut orders) = host.get_resource_mut::<Orders>() else {
        return;
    };
    orders.call_host(called.into_iter().flatten());
    let mut list = mem::take(&mut orders.list);
    let ended = host
        .get_resource_mut::<DimCells>()
        .map_or_else(Vec::new, |mut cells| cells.take_ended_closes());
    for Order { called, step } in &mut list {
        *step = settle(
            host,
            mem::replace(step, OrderStep::Waiting),
            &ended,
            next_tick,
        );
        if let Some(mut claims) = host.get_resource_mut::<FolderClaims>() {
            claims.release_failed(&called.order.key);
        }
    }
    if let Some(mut deleted) = host.get_resource_mut::<DeletedFolder>()
        && let DeletedFolder::Emptying(emptying) = &mut *deleted
    {
        wait_for(emptying);
        *deleted = DeletedFolder::Emptied;
    }
    for (called, result) in take_answered(&mut list) {
        if !matches!(called.caller, Caller::Start(_)) {
            answer(host, called, result);
        }
    }
    host.get_resource_or_init::<Orders>().list = list;
}

fn settle(
    host: &mut World,
    step: OrderStep,
    ended: &[EndedClose],
    next_tick: NextTick,
) -> OrderStep {
    let stopped = DimensionError::ServerStops(StoppedFiles::Unchanged);
    let error = match step {
        OrderStep::Waiting
        | OrderStep::Resolving(_)
        | OrderStep::Claiming(_)
        | OrderStep::AwaitingFlush(_)
        | OrderStep::Evicting(_)
        | OrderStep::CheckingDeletion(..)
        | OrderStep::ClosingDeleted(..) => stopped,
        OrderStep::Reading(task) => return OrderStep::Answered(wait_for(task)),
        OrderStep::Locking(_, task) => match wait_for(task) {
            Ok(_) => stopped,
            Err(error) => error.into(),
        },
        OrderStep::Unlisting(_, _, task) => match wait_for(task) {
            Ok(()) => stopped,
            Err(error) => error.into(),
        },
        OrderStep::Opening(outcome, opening) => opening.cancel(outcome),
        OrderStep::Saving(label) => {
            let written = host
                .get_resource_mut::<DimCells>()
                .and_then(|mut cells| cells.saved(label));
            return OrderStep::Saving(label).settled(written, next_tick);
        }
        OrderStep::Closing(label) => {
            let end = ended.iter().find(|end| end.label == label);
            let written = end.map(|end| end.written);
            return OrderStep::Closing(label).settled(written, next_tick);
        }
        step @ OrderStep::Answered(_) => return step,
    };
    OrderStep::Answered(Err(error))
}

fn advance_openings(host: &mut World) {
    let Some(mut orders) = host.get_resource_mut::<Orders>() else {
        return;
    };
    let mut list = mem::take(&mut orders.list);
    let began = Instant::now();
    let bounded = dimension_pool(host).is_some();
    let mut acted = false;
    for Order { called, step } in &mut list {
        if acted && bounded && began.elapsed() >= OPENING_BUDGET {
            break;
        }
        let (outcome, opening) = match mem::replace(step, OrderStep::Waiting) {
            OrderStep::Opening(outcome, opening) => (outcome, opening),
            other => {
                *step = other;
                continue;
            }
        };
        *step = match opening.advance(host, &mut acted) {
            OpeningProgress::Opening(opening) => OrderStep::Opening(outcome, opening),
            OpeningProgress::Ended(landed) => end_opening(host, &called.order.key, outcome, landed),
        };
    }
    for (called, result) in take_answered(&mut list) {
        host.get_resource_or_init::<Orders>().retry();
        answer(host, called, result);
    }
    host.get_resource_or_init::<Orders>().list = list;
}

fn end_opening(
    host: &mut World,
    key: &ResourceKeyBuf<Dimension>,
    outcome: DimensionOutcome,
    landed: Result<Entity, DimensionError>,
) -> OrderStep {
    if let Some(mut claims) = host.get_resource_mut::<FolderClaims>() {
        match landed {
            Ok(label) => claims.opened(key, label),
            Err(_) => claims.release_failed(key),
        }
    }
    OrderStep::Answered(landed.map(|_| outcome))
}

fn advance_first_start(host: &mut World) -> Result<(), StartError> {
    let passed = |waits_at: fn(&OrderStep) -> bool| {
        start_orders_passed(
            host.get_resource::<DeletedFolder>(),
            host.get_resource::<Orders>(),
            waits_at,
        )
    };
    match host.get_resource::<FirstStart>() {
        Some(FirstStart::Opening(files))
            if passed(|step| !matches!(step, OrderStep::Opening(_, Opening::Built(..)))) =>
        {
            let WorldFiles { settings, level } = files.clone();
            land_first_dimensions(host, settings, level)
        }
        Some(&FirstStart::Choosing { spawn, .. }) if passed(|_| true) => {
            finish_first_start(host, spawn)
        }
        _ => Ok(()),
    }
}

fn land_first_dimensions(
    host: &mut World,
    settings: Option<WorldGenSettings>,
    level: Option<LevelDat>,
) -> Result<(), StartError> {
    let settings = WorldFiles {
        settings,
        level: None,
    };
    write_first_files(host, settings)?;
    host.insert_resource(FirstStart::Choosing { level, spawn: None });
    advance_openings(host);
    Ok(())
}

fn finish_first_start(host: &mut World, spawn: Option<BlockPos>) -> Result<(), StartError> {
    let dimension = host
        .get_resource::<RunningDimensions>()
        .and_then(RunningDimensions::world_spawn)
        .map(|dimension| dimension.key.clone());
    let chosen = match (dimension, spawn) {
        (Some(_), None) => return Ok(()),
        (dimension, spawn) => dimension.zip(spawn),
    };
    let mut level = match host.get_resource::<FirstStart>() {
        Some(FirstStart::Choosing { level, .. }) => level.clone(),
        _ => return Ok(()),
    };
    if let Some((dimension, pos)) = chosen {
        let spawn = RespawnData {
            dimension,
            pos: pos.to_array(),
            yaw: 0.0,
            pitch: 0.0,
        };
        if let Some(level) = &mut level {
            level.spawn = spawn.clone();
        }
        host.insert_resource(SavedSpawn(spawn));
    }
    let level = WorldFiles {
        settings: None,
        level,
    };
    write_first_files(host, level)?;
    host.remove_resource::<FirstStart>();
    host.get_resource_or_init::<Orders>().retry();
    if let Some(mut cells) = host.get_resource_mut::<DimCells>() {
        cells.release_columns();
    }
    Ok(())
}

fn start_orders_passed(
    deleted: Option<&DeletedFolder>,
    orders: Option<&Orders>,
    waits_at: impl Fn(&OrderStep) -> bool,
) -> bool {
    deleted.is_some_and(|deleted| !matches!(deleted, DeletedFolder::BeforeStart))
        && orders.is_some_and(|orders| !orders.has_start_order(waits_at))
}

pub fn start_dimensions_ended() -> impl SystemCondition<()> {
    IntoSystem::into_system(no_start_order_is_left)
}

fn no_start_order_is_left(
    start_list: Option<Res<StartList>>,
    deleted: Option<Res<DeletedFolder>>,
    orders: Option<Res<Orders>>,
    first_start: Option<Res<FirstStart>>,
) -> bool {
    first_start.is_none()
        && (start_list.is_none()
            || start_orders_passed(deleted.as_deref(), orders.as_deref(), |_| true))
}

impl DimensionHost<'_, '_> {
    fn can_start(&self, called: &CalledOrder, deleted: &DeletedFolder) -> bool {
        let fills_deleted_folder = matches!(called.order.action, DimensionAction::Delete)
            && matches!(deleted, DeletedFolder::Waiting | DeletedFolder::Emptying(_));
        let before_first_start =
            self.first_start.is_some() && !matches!(called.caller, Caller::Start(_));
        !fills_deleted_folder && !before_first_start
    }

    fn carry_out(
        &self,
        CalledOrder { caller, order }: &CalledOrder,
        orders: &mut HostOrders,
    ) -> Result<OrderStep, DimensionError> {
        let key = &order.key;
        let open = self.running.find(key).map(|open| open.label);
        let ask = match &order.action {
            DimensionAction::Create(_) if open.is_some() => Err(DimensionError::Open),
            DimensionAction::Open | DimensionAction::OpenOrCreate(_) if let Some(label) = open => {
                return self.already_open(label, &order.action);
            }
            DimensionAction::Create(template) => self.asked(template).map(OpeningAsk::Create),
            DimensionAction::OpenOrCreate(template) => {
                self.asked(template).map(OpeningAsk::OpenOrCreate)
            }
            DimensionAction::Open => Ok(OpeningAsk::Open(match caller {
                Caller::Start(autosave) => *autosave,
                Caller::Host | Caller::Dimension(_) => Autosave::On,
            })),
            DimensionAction::Delete => {
                return self.check_deletion(key, open);
            }
            DimensionAction::SetOpenAtStart(open_at_start) => {
                return self.set_open_at_start(key, open, *open_at_start, orders);
            }
            DimensionAction::Save => {
                return self.save(open, orders);
            }
            DimensionAction::Evict => {
                return self.evict(open, orders);
            }
            DimensionAction::Close => {
                return self.close(open, orders);
            }
            DimensionAction::SetAutosave(autosave) => {
                return self.set_autosave(key, open, *autosave, orders);
            }
        };
        let ask = ask?;
        let sources = self.sources(key)?;
        Ok(OrderStep::Resolving(
            IoTaskPool::get().spawn(async move { sources.resolve(ask) }),
        ))
    }

    fn already_open(
        &self,
        label: Entity,
        action: &DimensionAction,
    ) -> Result<OrderStep, DimensionError> {
        if self.doors.state(label).is_some() {
            return Err(DimensionError::Evicted);
        }
        let (DimensionAction::OpenOrCreate(template), Ok((open, _))) =
            (action, self.settings.get(label))
        else {
            return Ok(OrderStep::Answered(Ok(DimensionOutcome::AlreadyOpen)));
        };
        let (open, asked) = (open.clone(), template.storage.clone());
        Ok(OrderStep::Reading(IoTaskPool::get().spawn(async move {
            check_storage(&open, &asked)?;
            Ok(DimensionOutcome::AlreadyOpen)
        })))
    }

    fn save(
        &self,
        open: Option<Entity>,
        orders: &mut HostOrders,
    ) -> Result<OrderStep, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        let (storage, _) = self
            .settings
            .get(label)
            .map_err(|_| DimensionError::NotOpen)?;
        if !self.access().writes(storage) {
            return Err(DimensionError::NoWriteRight);
        }
        orders.cells.request_save(label);
        Ok(OrderStep::Saving(label))
    }

    fn evict(
        &self,
        open: Option<Entity>,
        orders: &mut HostOrders,
    ) -> Result<OrderStep, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        self.doors.check_evict(label)?;
        orders
            .commands
            .entity(label)
            .try_insert(ClosedDoor::Evicted);
        Ok(OrderStep::Evicting(label))
    }

    fn close(
        &self,
        open: Option<Entity>,
        orders: &mut HostOrders,
    ) -> Result<OrderStep, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        self.doors.check_close(label)?;
        self.doors.close(label, orders.commands.reborrow());
        orders
            .commands
            .entity(label)
            .try_remove::<DimSubAppHandle>();
        Ok(OrderStep::Closing(label))
    }

    fn set_autosave(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        open: Option<Entity>,
        autosave: Autosave,
        orders: &mut HostOrders,
    ) -> Result<OrderStep, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        orders.commands.entity(label).try_insert(autosave);
        Ok(match &self.save {
            None => OrderStep::Answered(Ok(DimensionOutcome::Done)),
            Some(save) => {
                let change = StartListChange::Autosave(autosave);
                let update = orders.start_list.update(&save.0, key, change);
                OrderStep::Reading(IoTaskPool::get().spawn(async move {
                    update.write().await?;
                    Ok(DimensionOutcome::Done)
                }))
            }
        })
    }

    fn set_open_at_start(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        open: Option<Entity>,
        open_at_start: OpenAtStart,
        orders: &mut HostOrders,
    ) -> Result<OrderStep, DimensionError> {
        let settings = open.and_then(|label| self.settings.get(label).ok());
        if open_at_start == OpenAtStart::Yes
            && settings.is_some_and(|(storage, _)| !FolderAccess::Write.writes(storage))
        {
            return Err(DimensionError::NoFileToOpenAtStart);
        }
        let save = self.save.as_ref().ok_or(DimensionError::NoWriteRight)?;
        let sources = self.sources(key)?;
        let change = match (open_at_start, settings) {
            (OpenAtStart::No, _) => StartListChange::Remove,
            (OpenAtStart::Yes, Some((_, &autosave))) => {
                StartListChange::Put(StartDimension { autosave })
            }
            (OpenAtStart::Yes, None) => StartListChange::PutIfAbsent,
        };
        let update = orders.start_list.update(&save.0, key, change);
        Ok(OrderStep::Reading(IoTaskPool::get().spawn(async move {
            sources.check_open_at_start(open_at_start)?;
            update.write().await?;
            Ok(DimensionOutcome::Done)
        })))
    }

    fn check_deletion(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        open: Option<Entity>,
    ) -> Result<OrderStep, DimensionError> {
        if let Some(label) = open {
            self.doors.check_close(label)?;
        }
        let registries = self
            .registries
            .as_deref()
            .ok_or(DimensionError::NoRegistries)?;
        let Some(save) = &self.save else {
            return Err(match self.source {
                Some(_) => DimensionError::NoWriteRight,
                None => DimensionError::NoRecipe,
            });
        };
        let folder = dimension_folder(&save.0, key)?;
        let world = save.0.clone();
        let dimension = key.clone();
        let listed: Vec<_> = self
            .start_list
            .iter()
            .flat_map(|start_list| start_list.iter())
            .filter(|row| row.recipe.is_some())
            .map(|row| row.key.clone())
            .collect();
        let registries = (**registries).clone();
        Ok(OrderStep::CheckingDeletion(
            open,
            IoTaskPool::get().spawn(async move {
                DimensionDeletion::check(world, folder, &dimension, &listed, &registries)
            }),
        ))
    }

    fn access(&self) -> FolderAccess {
        FolderAccess::of(self.save.as_deref())
    }

    fn world_values(&self) -> WorldValues {
        WorldValues {
            seed: self
                .seed
                .as_deref()
                .copied()
                .unwrap_or_default()
                .0
                .cast_signed(),
            structures: self.structures.as_deref().copied().unwrap_or_default(),
        }
    }

    fn sources(&self, key: &ResourceKeyBuf<Dimension>) -> Result<DimensionSources, DimensionError> {
        let registries = self
            .registries
            .as_deref()
            .ok_or(DimensionError::NoRegistries)?;
        Ok(DimensionSources {
            dimension: key.clone(),
            world: self.source.as_ref().map(|source| WorldFolder {
                path: source.0.clone(),
                access: self.access(),
            }),
            values: self.world_values(),
            listed: self
                .start_list
                .as_ref()
                .and_then(|start_list| start_list.find(key)?.recipe.clone()),
            registries: (**registries).clone(),
            generators: self.generators.as_deref().cloned().unwrap_or_default(),
        })
    }

    fn asked(&self, template: &DimensionTemplate) -> Result<AskedDimension, DimensionError> {
        let recipe = self.recipe_of(template)?;
        if template.open_at_start == OpenAtStart::Yes {
            if !FolderAccess::Write.writes(&template.storage) {
                return Err(DimensionError::NoFileToOpenAtStart);
            }
            if self.save.is_none() {
                return Err(DimensionError::NoWriteRight);
            }
        }
        Ok(AskedDimension {
            recipe,
            storage: template.storage.clone(),
            autosave: template.autosave,
            open_at_start: template.open_at_start,
        })
    }

    fn recipe_of(&self, template: &DimensionTemplate) -> Result<DimensionRecipe, DimensionError> {
        let registries = self
            .registries
            .as_deref()
            .ok_or(DimensionError::NoRegistries)?;
        let dimension_type = registries
            .id(&template.dimension_type)
            .map_err(|_| DimensionError::NoDimensionType(template.dimension_type.clone()))?;
        let generator = template.generator.clone()?;
        let Some(row) = self
            .generators
            .as_ref()
            .and_then(|types| types.get(generator.location()))
        else {
            return Err(DimensionError::NoGeneratorType(generator));
        };
        let world = self.world_values();
        Ok(DimensionRecipe {
            dimension_type,
            generator: (row.read)(&generator)?,
            seed: template
                .seed
                .map_or(world.seed, |seed| seed.0.cast_signed()),
            structures: template.structures.unwrap_or(world.structures),
        })
    }
}
