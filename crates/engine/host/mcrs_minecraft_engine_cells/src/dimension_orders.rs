use std::collections::BTreeSet;
use std::mem;
use std::path::Path;
use std::time::Instant;

use crate::start_list::StartListWriter;
use crate::sub_app_builder::{DimSpawnRequest, FirstWrites};
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::SystemCondition;
use bevy_ecs::system::{Commands, IntoSystem, Query, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_platform::cell::SyncCell;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{IoTaskPool, Task};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{RunningDimensions, WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::{
    DimensionAction, DimensionAnswer, DimensionError, DimensionOrder, DimensionOrders,
    DimensionOutcome, DimensionStorage, DimensionTemplate, FirstStart, GeneratorTypes, OpenAtStart,
    StartList,
};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_registries::{CurrentRegistries, Resolver};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{
    Autosave, DeletionError, DimensionDeletion, SaveError, StartDimension, StartListChange,
    empty_deleted_dimensions,
};
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use tracing::{error, warn};

use crate::dim::DimSubAppHandle;
use crate::dim_cells::{ClosingDimensions, DimCells};
use crate::dim_opening::{
    AskedOpening, OPENING_BUDGET, Opening, OpeningProgress, StartError, StartFailures,
    dimension_pool, write_first_files,
};
use crate::dimension_door::{ClosedDoor, DimensionDoors};
use crate::folder_claims::{Claimed, FolderClaims, TakenLock};
use crate::resolve_dimension::{
    AskedDimension, DimensionSources, OpeningAsk, ResolvedDimension, WorldAccess, WorldFolder,
    WorldValues, check_storage, dimension_folder,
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

impl CalledOrder {
    fn can_name_folder(&self) -> bool {
        match &self.order.action {
            DimensionAction::Open => true,
            DimensionAction::Create(template) | DimensionAction::OpenOrCreate(template) => {
                matches!(
                    template.storage,
                    DimensionStorage::Folder(_) | DimensionStorage::ReadOnly(_)
                )
            }
            _ => false,
        }
    }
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
    Opening(DimensionOutcome, Opening),
    Saving(Entity),
    Evicting(Entity),
    Closing(Entity),
    CheckingDeletion(Task<Result<DimensionDeletion, DeletionError>>),
    Unlisting(DimensionDeletion, Task<Result<(), SaveError>>),
    ClosingDeleted(DimensionDeletion),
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

    fn call_before_waiting(&mut self, called: impl IntoIterator<Item = CalledOrder>) {
        let (waiting, started): (Vec<_>, _) = mem::take(&mut self.list)
            .into_iter()
            .partition(|order| matches!(order.step, OrderStep::Waiting));
        self.list = started;
        self.call(called);
        self.list.extend(waiting);
    }

    fn cancel_openings(&mut self) {
        self.list
            .retain(|order| !matches!(order.step, OrderStep::Opening(..)));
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

impl HostOrders<'_, '_> {
    fn change_start_list(
        &mut self,
        world: &Path,
        key: &ResourceKeyBuf<Dimension>,
        change: StartListChange,
    ) -> OrderStep {
        let update = self
            .start_list
            .update(world.to_owned(), key.clone(), change);
        OrderStep::Reading(IoTaskPool::get().spawn(async move {
            update.write().await?;
            Ok(DimensionOutcome::Done)
        }))
    }
}

pub(crate) fn start_orders(
    dimensions: DimensionHost,
    mut orders: ResMut<Orders>,
    mut called: ResMut<DimensionOrders>,
    deleted: Res<DeletedFolder>,
    mut host: HostOrders,
) {
    orders.call(called.0.drain(..).map(|order| CalledOrder {
        caller: Caller::Host,
        order,
    }));
    orders.can_start = false;
    let mut earlier = BTreeSet::new();
    for Order { called, step } in &mut orders.list {
        let key = &called.order.key;
        if matches!(step, OrderStep::Waiting)
            && !earlier.contains(key)
            && dimensions.can_start(called, &deleted)
        {
            *step = dimensions
                .carry_out(called, &mut host)
                .unwrap_or_else(|error| OrderStep::Answered(Err(error)));
        }
        if !matches!(step, OrderStep::Answered(_)) {
            earlier.insert(key.clone());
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
    closing: ClosingOrders,
    mut cells: ResMut<DimCells>,
    mut commands: Commands,
) {
    let ended = cells.take_ended_closes();
    let Orders {
        list,
        can_start,
        logged_differences,
    } = &mut *orders;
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
                    opening.open(key, *resolved)
                }
                Some(Err(error)) => {
                    opening.claims.release_failed(key);
                    OrderStep::Answered(Err(error.into()))
                }
            },
            OrderStep::Saving(label) => match cells.saved(label) {
                None => OrderStep::Saving(label),
                Some(written) => OrderStep::written(written),
            },
            OrderStep::Evicting(label) if closing.doors.is_empty(label) => {
                OrderStep::Answered(Ok(DimensionOutcome::Done))
            }
            step @ OrderStep::Evicting(_) => step,
            OrderStep::Closing(label) => match ended.iter().find(|end| end.label == label) {
                None => OrderStep::Closing(label),
                Some(end) => OrderStep::written(end.written),
            },
            OrderStep::CheckingDeletion(mut task) => match check_ready(&mut task) {
                None => OrderStep::CheckingDeletion(task),
                Some(Err(error)) => OrderStep::Answered(Err(error.into())),
                Some(Ok(deletion)) => {
                    closing.unlist(key, deletion, &mut opening.start_list, commands.reborrow())
                }
            },
            OrderStep::Unlisting(deletion, mut task) => match check_ready(&mut task) {
                None => OrderStep::Unlisting(deletion, task),
                Some(Ok(())) => {
                    if let Some(open) = closing.open.find(key) {
                        commands.entity(open.label).try_remove::<DimSubAppHandle>();
                    }
                    OrderStep::ClosingDeleted(deletion)
                }
                Some(Err(error)) => {
                    closing.open_door(key, commands.reborrow());
                    OrderStep::Answered(Err(error.into()))
                }
            },
            step @ OrderStep::ClosingDeleted(_) if cells.holds_writes_of(key) => step,
            OrderStep::ClosingDeleted(deletion) => run_deletion(deletion),
        };
        if called.can_name_folder()
            && matches!(
                step,
                OrderStep::Waiting | OrderStep::Resolving(_) | OrderStep::Claiming(_)
            )
        {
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
pub(crate) struct ClosingOrders<'w, 's> {
    open: Res<'w, RunningDimensions>,
    doors: DimensionDoors<'w, 's>,
}

impl ClosingOrders<'_, '_> {
    fn unlist(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        deletion: DimensionDeletion,
        start_list: &mut StartListWriter,
        mut commands: Commands,
    ) -> OrderStep {
        if let Some(damage) = deletion.damage() {
            warn!(dimension = %key, error = %damage, "a damaged dimension is deleted");
        }
        if let Some(open) = self.open.find(key) {
            if let Err(error) = self.doors.check_close(open.label) {
                return OrderStep::Answered(Err(error));
            }
            self.doors.close(open.label, commands.reborrow());
        }
        let update = start_list.update(
            deletion.world().to_owned(),
            key.clone(),
            StartListChange::Remove,
        );
        OrderStep::Unlisting(deletion, IoTaskPool::get().spawn(update.write()))
    }

    fn open_door(&self, key: &ResourceKeyBuf<Dimension>, mut commands: Commands) {
        if let Some(open) = self.open.find(key)
            && self.doors.state(open.label) == Some(ClosedDoor::Closing)
        {
            commands.entity(open.label).try_remove::<ClosedDoor>();
        }
    }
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
            return self.open(key, *resolved);
        };
        if turn == FolderTurn::EarlierCall {
            return OrderStep::Claiming(resolved);
        }
        match self.claims.claim(key, folder) {
            Ok(Claimed::Locked) => self.open(key, *resolved),
            Ok(Claimed::ToLock(folders)) => OrderStep::Locking(
                resolved,
                IoTaskPool::get().spawn(async move { folders.lock() }),
            ),
            Ok(Claimed::AfterAnotherLock) => OrderStep::Claiming(resolved),
            Err(error) => OrderStep::Answered(Err(error)),
        }
    }

    fn open(&mut self, key: &ResourceKeyBuf<Dimension>, resolved: ResolvedDimension) -> OrderStep {
        let ResolvedDimension {
            recipe,
            storage,
            autosave,
            new_file,
            start_change,
            outcome,
            ..
        } = resolved;
        let start_list = self
            .save
            .as_ref()
            .zip(start_change)
            .map(|(save, change)| self.start_list.update(save.0.clone(), key.clone(), change));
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
    let Some(mut orders) = host.get_resource_mut::<Orders>() else {
        return Ok(());
    };
    let mut list = mem::take(&mut orders.list);
    let saves_last = host
        .get_resource::<DimCells>()
        .is_some_and(DimCells::saves_last);
    if !saves_last {
        advance_openings(host, &mut list);
    }
    host.get_resource_or_init::<Orders>().list = list;
    let started = StartFailures::check(host).and_then(|()| finish_first_start(host));
    if saves_last || started.is_err() {
        host.remove_resource::<FirstStart>();
        host.get_resource_or_init::<Orders>().cancel_openings();
    }
    started
}

fn advance_openings(host: &mut World, list: &mut Vec<Order>) {
    let began = Instant::now();
    let bounded = dimension_pool(host).is_some();
    let mut acted = false;
    for Order { called, step } in list.iter_mut() {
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
    answer_openings(host, list);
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

fn answer_openings(host: &mut World, list: &mut Vec<Order>) {
    for (called, result) in take_answered(list) {
        host.get_resource_or_init::<Orders>().retry();
        answer(host, called, result);
    }
}

fn finish_first_start(host: &mut World) -> Result<(), StartError> {
    if !host.contains_resource::<FirstStart>()
        || !start_orders_passed(
            host.get_resource::<DeletedFolder>(),
            host.get_resource::<Orders>(),
            |step| !matches!(step, OrderStep::Opening(_, Opening::Built(..))),
        )
    {
        return Ok(());
    }
    let mut list = mem::take(&mut host.get_resource_or_init::<Orders>().list);
    for Order { called, step } in &mut list {
        *step = match mem::replace(step, OrderStep::Waiting) {
            OrderStep::Opening(outcome, Opening::Built(landing, sub_app)) => {
                let landed = landing.land(host, SyncCell::to_inner(*sub_app));
                end_opening(host, &called.order.key, outcome, Ok(landed))
            }
            step => step,
        };
    }
    answer_openings(host, &mut list);
    host.get_resource_or_init::<Orders>().list = list;
    StartFailures::check(host)?;
    match host.remove_resource::<FirstStart>() {
        Some(FirstStart(files)) => {
            host.get_resource_or_init::<Orders>().retry();
            write_first_files(host, files)
        }
        None => Ok(()),
    }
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
) -> bool {
    start_list.is_none() || start_orders_passed(deleted.as_deref(), orders.as_deref(), |_| true)
}

impl DimensionHost<'_, '_> {
    fn can_start(&self, called: &CalledOrder, deleted: &DeletedFolder) -> bool {
        let order = &called.order;
        let closes = self
            .running
            .find(&order.key)
            .is_some_and(|open| self.closing.0.contains(&open.label));
        let fills_deleted_folder = matches!(order.action, DimensionAction::Delete)
            && matches!(deleted, DeletedFolder::Waiting | DeletedFolder::Emptying(_));
        let before_first_start =
            self.first_start.is_some() && !matches!(called.caller, Caller::Start(_));
        !closes && !fills_deleted_folder && !before_first_start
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
                orders.change_start_list(&save.0, key, StartListChange::Autosave(autosave))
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
            && settings.is_some_and(|(storage, _)| !WorldAccess::Write.writes(storage))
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
        let update = orders
            .start_list
            .update(save.0.clone(), key.clone(), change);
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
            IoTaskPool::get().spawn(async move {
                DimensionDeletion::check(world, folder, &dimension, &listed, &registries)
            }),
        ))
    }

    fn access(&self) -> WorldAccess {
        WorldAccess::of(self.save.as_deref())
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
            if !WorldAccess::Write.writes(&template.storage) {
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
