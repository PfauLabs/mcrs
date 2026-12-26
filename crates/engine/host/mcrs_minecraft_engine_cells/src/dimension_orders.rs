use std::collections::BTreeSet;
use std::mem;
use std::path::Path;

use crate::start_list::StartListWriter;
use crate::sub_app_builder::{DimSpawnRequest, FirstWrites};
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader};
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
    StartList,
};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_region_disk::region_dir;
use mcrs_minecraft_registries::{CurrentRegistries, Resolver};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{
    Autosave, DeletionError, DimensionDeletion, SaveError, StartDimension, StartListChange,
    empty_deleted_dimensions,
};
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use tracing::{error, warn};

use crate::dim_cells::{ClosingDimensions, DimCells, Written};
use crate::dim_opening::{AskedOpening, EndedOpening, Openings, StartError, StartFailures};
use crate::dimension_door::{ClosedDoor, DimensionDoors};
use crate::folder_claims::{Claimed, FolderClaims, TakenLock};
use crate::resolve_dimension::{
    AskedDimension, DimensionSources, OpeningAsk, ResolvedDimension, WorldAccess, WorldFolder,
    WorldValues,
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

impl Caller {
    fn dimension(&self) -> Option<&CallingDimension> {
        match self {
            Self::Start(_) | Self::Host => None,
            Self::Dimension(dimension) => Some(dimension),
        }
    }
}

struct CalledOrder {
    caller: Caller,
    order: DimensionOrder,
}

#[derive(Resource, Default)]
pub(crate) struct CalledOrders {
    arrived: Vec<CalledOrder>,
    held: Vec<CalledOrder>,
}

pub(crate) fn hold_orders(host: &mut World, label: Entity, orders: Vec<DimensionOrder>) {
    if orders.is_empty() {
        return;
    }
    let Some(key) = host.get::<ResourceKeyBuf<Dimension>>(label).cloned() else {
        return;
    };
    let caller = CallingDimension { key, label };
    let called = orders.into_iter().map(|order| CalledOrder {
        caller: Caller::Dimension(caller.clone()),
        order,
    });
    if let Some(mut orders) = host.get_resource_mut::<CalledOrders>() {
        orders.arrived.extend(called);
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
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn orders_wait(called: Res<CalledOrders>, orders: Res<DimensionOrders>) -> bool {
    !called.arrived.is_empty() || !called.held.is_empty() || !orders.0.is_empty()
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn orders_run(running: Res<RunningOrders>) -> bool {
    running
        .orders
        .iter()
        .any(|running| !matches!(running.step, OrderStep::Opening(_)))
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn openings_ended(openings: Res<Openings>) -> bool {
    openings.any_ended()
}

enum Progress {
    Answered(Result<DimensionOutcome, DimensionError>),
    Running(OrderStep),
}

impl Progress {
    fn failed(error: DimensionError) -> Self {
        Self::Answered(Err(error))
    }
}

enum OrderStep {
    Reading(Task<Result<DimensionOutcome, DimensionError>>),
    Resolving(Task<Result<ResolvedDimension, DimensionError>>),
    Claiming(Box<ResolvedDimension>),
    Locking(
        Box<ResolvedDimension>,
        Task<Result<Vec<TakenLock>, SaveError>>,
    ),
    Opening(DimensionOutcome),
    Saving(Entity),
    Evicting(Entity),
    Closing(Entity),
    CheckingDeletion(Task<Result<DimensionDeletion, DeletionError>>),
    Unlisting(DimensionDeletion, Task<Result<(), SaveError>>),
    ClosingDeleted(DimensionDeletion, Entity),
}

struct RunningOrder {
    called: CalledOrder,
    step: OrderStep,
}

#[derive(Resource, Default)]
pub(crate) struct RunningOrders {
    orders: Vec<RunningOrder>,
    logged_differences: BTreeSet<String>,
}

impl RunningOrders {
    fn holds(&self, key: &ResourceKeyBuf<Dimension>) -> bool {
        self.orders
            .iter()
            .any(|running| running.called.order.key == *key)
    }

    fn take_opening(
        &mut self,
        key: &ResourceKeyBuf<Dimension>,
    ) -> Option<(CalledOrder, DimensionOutcome)> {
        let RunningOrder { called, step } = self
            .orders
            .extract_if(.., |running| {
                running.called.order.key == *key && matches!(running.step, OrderStep::Opening(_))
            })
            .next()?;
        match step {
            OrderStep::Opening(outcome) => Some((called, outcome)),
            _ => None,
        }
    }

    fn log_difference(&mut self, key: &ResourceKeyBuf<Dimension>, resolved: &ResolvedDimension) {
        if let DimensionOutcome::LoadedOther(field) = resolved.outcome {
            let generator = resolved.recipe.generator.location();
            if self.logged_differences.insert(generator.to_owned()) {
                warn!(
                    dimension = %key,
                    generator,
                    ?field,
                    "the saved recipe differs from the template; the dimension opens with the saved recipe"
                );
            }
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct OrderAnswers<'w, 's> {
    cells: ResMut<'w, DimCells>,
    start_failures: ResMut<'w, StartFailures>,
    commands: Commands<'w, 's>,
}

impl OrderAnswers<'_, '_> {
    fn send(&mut self, called: CalledOrder, result: Result<DimensionOutcome, DimensionError>) {
        let CalledOrder { caller, order } = called;
        if matches!(caller, Caller::Start(_)) {
            if let Err(error) = result {
                self.start_failures.add(order.key, error);
            }
            return;
        }
        if let Err(error) = &result {
            error!(dimension = %order.key, %error, "an order for a dimension failed");
        }
        let answer = DimensionAnswer {
            request: order.request,
            key: order.key,
            result,
        };
        match caller {
            Caller::Start(_) => {}
            Caller::Host => self
                .commands
                .queue(move |world: &mut World| answer.deliver(world)),
            Caller::Dimension(caller) => self.cells.deliver_dimension_answer(caller.label, answer),
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct HostOrders<'w, 's> {
    answers: OrderAnswers<'w, 's>,
    closing: ResMut<'w, ClosingDimensions>,
    start_list: ResMut<'w, StartListWriter>,
}

impl HostOrders<'_, '_> {
    fn change_start_list(
        &mut self,
        world: &Path,
        key: &ResourceKeyBuf<Dimension>,
        change: StartListChange,
    ) -> Progress {
        let update = self
            .start_list
            .update(world.to_owned(), key.clone(), change);
        Progress::Running(OrderStep::Reading(IoTaskPool::get().spawn(async move {
            update.write().await?;
            Ok(DimensionOutcome::Done)
        })))
    }
}

pub(crate) fn carry_out_orders(
    dimensions: DimensionHost,
    openings: Res<Openings>,
    mut called: ResMut<CalledOrders>,
    mut orders: ResMut<DimensionOrders>,
    mut running: ResMut<RunningOrders>,
    mut deleted: ResMut<DeletedFolder>,
    mut host: HostOrders,
) {
    let CalledOrders { arrived, held } = &mut *called;
    arrived.extend(orders.0.drain(..).map(|order| CalledOrder {
        caller: Caller::Host,
        order,
    }));
    arrived.sort_by(|left, right| left.caller.dimension().cmp(&right.caller.dimension()));
    held.append(arrived);
    for called in mem::take(held) {
        let key = &called.order.key;
        let is_start = matches!(called.caller, Caller::Start(_));
        let waits = (dimensions.first_start.is_some() && !is_start)
            || running.holds(key)
            || openings.opens(key)
            || dimensions
                .running
                .find(key)
                .is_some_and(|open| host.closing.0.contains(&open.label))
            || (matches!(called.order.action, DimensionAction::Delete)
                && deleted.is_emptied_later());
        if waits {
            held.push(called);
            continue;
        }
        match dimensions.carry_out(&called, &mut host) {
            Progress::Answered(result) => host.answers.send(called, result),
            Progress::Running(step) => running.orders.push(RunningOrder { called, step }),
        }
    }
}

pub(crate) fn advance_orders(
    mut running: ResMut<RunningOrders>,
    mut opening: OpeningOrders,
    mut closing: ClosingOrders,
    mut answers: OrderAnswers,
) {
    for RunningOrder { called, step } in mem::take(&mut running.orders) {
        let key = &called.order.key;
        let progress = match step {
            OrderStep::Reading(mut task) => check_ready(&mut task).map_or_else(
                || Progress::Running(OrderStep::Reading(task)),
                Progress::Answered,
            ),
            OrderStep::Resolving(mut task) => match check_ready(&mut task) {
                None => Progress::Running(OrderStep::Resolving(task)),
                Some(Err(error)) => Progress::Answered(Err(error)),
                Some(Ok(resolved)) => {
                    running.log_difference(key, &resolved);
                    if let (Caller::Start(_), Some(source)) =
                        (&called.caller, resolved.unused_source)
                    {
                        warn!(
                            dimension = %key,
                            unused_source = %source,
                            "the dimension opens from its dimension.dat; another source has a recipe for it, and that recipe is not used"
                        );
                    }
                    opening.claim_folder(&called, Box::new(resolved))
                }
            },
            OrderStep::Claiming(resolved) => opening.claim_folder(&called, resolved),
            OrderStep::Locking(resolved, mut task) => match check_ready(&mut task) {
                None => Progress::Running(OrderStep::Locking(resolved, task)),
                Some(Ok(taken)) => {
                    opening.claims.hold(taken);
                    opening.open(&called, *resolved)
                }
                Some(Err(error)) => {
                    opening.claims.release_failed(key);
                    Progress::Answered(Err(error.into()))
                }
            },
            step @ OrderStep::Opening(_) => Progress::Running(step),
            OrderStep::Saving(label) => match answers.cells.saved(label) {
                Written::Waiting => Progress::Running(OrderStep::Saving(label)),
                Written::Yes => Progress::Answered(Ok(DimensionOutcome::Done)),
                Written::No => Progress::Answered(Err(DimensionError::NotWritten)),
            },
            OrderStep::Evicting(label) if closing.doors.is_empty(label) => {
                Progress::Answered(Ok(DimensionOutcome::Done))
            }
            step @ OrderStep::Evicting(_) => Progress::Running(step),
            OrderStep::Closing(label) => match answers.cells.closed(label) {
                Written::Waiting => Progress::Running(OrderStep::Closing(label)),
                Written::Yes => Progress::Answered(Ok(DimensionOutcome::Done)),
                Written::No => Progress::Answered(Err(DimensionError::NotWritten)),
            },
            OrderStep::CheckingDeletion(mut task) => match check_ready(&mut task) {
                None => Progress::Running(OrderStep::CheckingDeletion(task)),
                Some(Err(error)) => Progress::Answered(Err(error.into())),
                Some(Ok(deletion)) => closing.unlist(
                    key,
                    deletion,
                    &mut opening.start_list,
                    answers.commands.reborrow(),
                ),
            },
            OrderStep::Unlisting(deletion, mut task) => match check_ready(&mut task) {
                None => Progress::Running(OrderStep::Unlisting(deletion, task)),
                Some(Ok(())) => match closing.open.find(key).map(|open| open.label) {
                    None => run_deletion(deletion),
                    Some(label) => {
                        closing.close(label);
                        Progress::Running(OrderStep::ClosingDeleted(deletion, label))
                    }
                },
                Some(Err(error)) => {
                    closing.open_door(key, answers.commands.reborrow());
                    Progress::Answered(Err(error.into()))
                }
            },
            OrderStep::ClosingDeleted(deletion, label) => match answers.cells.closed(label) {
                Written::Waiting => Progress::Running(OrderStep::ClosingDeleted(deletion, label)),
                Written::Yes | Written::No => run_deletion(deletion),
            },
        };
        match progress {
            Progress::Answered(result) => answers.send(called, result),
            Progress::Running(step) => running.orders.push(RunningOrder { called, step }),
        }
    }
}

fn run_deletion(deletion: DimensionDeletion) -> Progress {
    Progress::Running(OrderStep::Reading(IoTaskPool::get().spawn(async move {
        deletion.run()?;
        Ok(DimensionOutcome::Done)
    })))
}

#[derive(SystemParam)]
pub(crate) struct ClosingOrders<'w, 's> {
    open: Res<'w, RunningDimensions>,
    doors: DimensionDoors<'w, 's>,
    queue: ResMut<'w, ClosingDimensions>,
}

impl ClosingOrders<'_, '_> {
    fn unlist(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        deletion: DimensionDeletion,
        start_list: &mut StartListWriter,
        mut commands: Commands,
    ) -> Progress {
        if let Some(damage) = deletion.damage() {
            warn!(dimension = %key, error = %damage, "a damaged dimension is deleted");
        }
        if let Some(open) = self.open.find(key) {
            if let Err(error) = self.doors.check_close(open.label) {
                return Progress::Answered(Err(error));
            }
            self.doors.close(open.label, commands.reborrow());
        }
        let update = start_list.update(
            deletion.world().to_owned(),
            key.clone(),
            StartListChange::Remove,
        );
        Progress::Running(OrderStep::Unlisting(
            deletion,
            IoTaskPool::get().spawn(update.write()),
        ))
    }

    fn close(&mut self, label: Entity) {
        self.queue.0.push(label);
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
    open: Res<'w, RunningDimensions>,
    openings: ResMut<'w, Openings>,
    claims: ResMut<'w, FolderClaims>,
    save: Option<Res<'w, WorldSave>>,
    start_list: ResMut<'w, StartListWriter>,
}

impl OpeningOrders<'_> {
    fn claim_folder(&mut self, called: &CalledOrder, resolved: Box<ResolvedDimension>) -> Progress {
        let key = &called.order.key;
        let Some(folder) = &resolved.folder else {
            return self.open(called, *resolved);
        };
        match self.claims.claim(key, folder) {
            Ok(Claimed::Locked) => self.open(called, *resolved),
            Ok(Claimed::ToLock(folders)) => Progress::Running(OrderStep::Locking(
                resolved,
                IoTaskPool::get().spawn(async move { folders.lock() }),
            )),
            Ok(Claimed::AfterAnotherLock) => Progress::Running(OrderStep::Claiming(resolved)),
            Err(error) => Progress::Answered(Err(error)),
        }
    }

    fn open(&mut self, called: &CalledOrder, resolved: ResolvedDimension) -> Progress {
        let key = &called.order.key;
        if self.openings.opens(key) || self.open.iter().any(|open| open.key == *key) {
            self.claims.release_failed(key);
            return Progress::Answered(Err(DimensionError::Open));
        }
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
        self.openings.ask(AskedOpening {
            request: DimSpawnRequest {
                dimension: key.clone(),
                recipe,
                storage,
                autosave,
            },
            first_writes: FirstWrites {
                dimension: new_file,
                start_list,
            },
        });
        Progress::Running(OrderStep::Opening(outcome))
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenListedDimensions;

#[derive(Resource, Default)]
pub(crate) enum DeletedFolder {
    #[default]
    BeforeStart,
    Waiting,
    Emptying(Task<()>),
    Emptied,
}

impl DeletedFolder {
    fn is_emptied_later(&mut self) -> bool {
        if let Self::Emptying(emptying) = self
            && check_ready(emptying).is_some()
        {
            *self = Self::Emptied;
        }
        matches!(self, Self::Waiting | Self::Emptying(_))
    }
}

pub(crate) fn open_listed_dimensions(
    mut asked: MessageReader<OpenListedDimensions>,
    start_list: Option<Res<StartList>>,
    mut called: ResMut<CalledOrders>,
    mut deleted: ResMut<DeletedFolder>,
) {
    asked.clear();
    *deleted = DeletedFolder::Waiting;
    called.arrived.extend(
        start_list
            .iter()
            .flat_map(|start_list| start_list.iter())
            .map(|row| CalledOrder {
                caller: Caller::Start(row.autosave),
                order: DimensionOrder {
                    request: Entity::PLACEHOLDER,
                    key: row.key.clone(),
                    action: DimensionAction::Open,
                },
            }),
    );
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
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
    let Some(mut openings) = host.get_resource_mut::<Openings>() else {
        return Ok(());
    };
    let mut openings = mem::take(&mut *openings);
    if host
        .get_resource::<DimCells>()
        .is_some_and(DimCells::saves_last)
    {
        return Ok(());
    }
    openings.advance(host);
    let started = StartFailures::check(host).and_then(|()| {
        if host.contains_resource::<FirstStart>() && start_list_is_resolved(host) {
            openings.finish_first_start(host)
        } else {
            Ok(())
        }
    });
    if started.is_ok() {
        host.insert_resource(openings);
    } else {
        host.remove_resource::<FirstStart>();
    }
    started
}

fn start_list_is_resolved(host: &World) -> bool {
    start_orders_left_behind(
        host.get_resource::<DeletedFolder>(),
        host.get_resource::<CalledOrders>(),
        host.get_resource::<RunningOrders>(),
        |step| !matches!(step, OrderStep::Opening(_)),
    )
}

fn start_orders_left_behind(
    deleted: Option<&DeletedFolder>,
    called: Option<&CalledOrders>,
    running: Option<&RunningOrders>,
    waits_for: fn(&OrderStep) -> bool,
) -> bool {
    let is_start = |called: &CalledOrder| matches!(called.caller, Caller::Start(_));
    let asked = deleted.is_some_and(|deleted| !matches!(deleted, DeletedFolder::BeforeStart));
    let queued =
        called.is_some_and(|called| called.arrived.iter().chain(&called.held).any(is_start));
    let waiting = running.is_some_and(|running| {
        running
            .orders
            .iter()
            .any(|running| is_start(&running.called) && waits_for(&running.step))
    });
    asked && !queued && !waiting
}

pub fn start_dimensions_ended() -> impl SystemCondition<()> {
    IntoSystem::into_system(no_start_order_is_left)
}

fn no_start_order_is_left(
    start_list: Option<Res<StartList>>,
    deleted: Option<Res<DeletedFolder>>,
    called: Option<Res<CalledOrders>>,
    running: Option<Res<RunningOrders>>,
) -> bool {
    start_list.is_none()
        || start_orders_left_behind(
            deleted.as_deref(),
            called.as_deref(),
            running.as_deref(),
            |_| true,
        )
}

pub(crate) fn answer_ended_openings(
    mut openings: ResMut<Openings>,
    mut running: ResMut<RunningOrders>,
    mut called: ResMut<CalledOrders>,
    mut claims: ResMut<FolderClaims>,
    mut answers: OrderAnswers,
) {
    for EndedOpening { dimension, result } in openings.take_ended() {
        let own = running.take_opening(&dimension);
        match result {
            Ok(label) => {
                claims.opened(&dimension, label);
                if let Some((order, outcome)) = own {
                    answers.send(order, Ok(outcome));
                }
            }
            Err(error) => {
                claims.release_failed(&dimension);
                let text = error.to_string();
                if let Some((order, _)) = own {
                    answers.send(order, Err(error));
                }
                for order in called.take_openings_of(&dimension) {
                    let error = DimensionError::EarlierOpening(text.clone());
                    answers.send(order, Err(error));
                }
            }
        }
    }
}

impl CalledOrders {
    fn take_openings_of(&mut self, key: &ResourceKeyBuf<Dimension>) -> Vec<CalledOrder> {
        let mut only_openings = true;
        self.held
            .extract_if(.., |called| {
                if called.order.key != *key {
                    return false;
                }
                only_openings &= matches!(
                    called.order.action,
                    DimensionAction::Create(_)
                        | DimensionAction::Open
                        | DimensionAction::OpenOrCreate(_)
                );
                only_openings
            })
            .collect()
    }
}

impl DimensionHost<'_, '_> {
    fn carry_out(
        &self,
        CalledOrder { caller, order }: &CalledOrder,
        orders: &mut HostOrders,
    ) -> Progress {
        let key = &order.key;
        let open = self.running.find(key).map(|open| open.label);
        let ask = match &order.action {
            DimensionAction::Create(_) if open.is_some() => Err(DimensionError::Open),
            DimensionAction::Open | DimensionAction::OpenOrCreate(_) if let Some(label) = open => {
                return Progress::Answered(match self.doors.state(label) {
                    Some(_) => Err(DimensionError::Evicted),
                    None => Ok(DimensionOutcome::AlreadyOpen),
                });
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
                return self
                    .check_deletion(key, open)
                    .unwrap_or_else(Progress::failed);
            }
            DimensionAction::SetOpenAtStart(open_at_start) => {
                return self
                    .set_open_at_start(key, open, *open_at_start, orders)
                    .unwrap_or_else(Progress::failed);
            }
            DimensionAction::Save => {
                return self.save(open, orders).unwrap_or_else(Progress::failed);
            }
            DimensionAction::Evict => {
                return self.evict(open, orders).unwrap_or_else(Progress::failed);
            }
            DimensionAction::Close => {
                return self.close(open, orders).unwrap_or_else(Progress::failed);
            }
            DimensionAction::SetAutosave(autosave) => {
                return self
                    .set_autosave(key, open, *autosave, orders)
                    .unwrap_or_else(Progress::failed);
            }
        };
        match ask.and_then(|ask| Ok((ask, self.sources(key)?))) {
            Ok((ask, sources)) => Progress::Running(OrderStep::Resolving(
                IoTaskPool::get().spawn(async move { sources.resolve(ask) }),
            )),
            Err(error) => Progress::failed(error),
        }
    }

    fn save(
        &self,
        open: Option<Entity>,
        orders: &mut HostOrders,
    ) -> Result<Progress, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        let (storage, _) = self
            .settings
            .get(label)
            .map_err(|_| DimensionError::NotOpen)?;
        if self.save.is_none() || !storage.is_saved() {
            return Err(DimensionError::NoWriteRight);
        }
        orders.answers.cells.request_save(label);
        Ok(Progress::Running(OrderStep::Saving(label)))
    }

    fn evict(
        &self,
        open: Option<Entity>,
        orders: &mut HostOrders,
    ) -> Result<Progress, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        self.doors.check_evict(label)?;
        orders
            .answers
            .commands
            .entity(label)
            .try_insert(ClosedDoor::Evicted);
        Ok(Progress::Running(OrderStep::Evicting(label)))
    }

    fn close(
        &self,
        open: Option<Entity>,
        orders: &mut HostOrders,
    ) -> Result<Progress, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        self.doors.check_close(label)?;
        self.doors.close(label, orders.answers.commands.reborrow());
        orders.closing.0.push(label);
        Ok(Progress::Running(OrderStep::Closing(label)))
    }

    fn set_autosave(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        open: Option<Entity>,
        autosave: Autosave,
        orders: &mut HostOrders,
    ) -> Result<Progress, DimensionError> {
        let label = open.ok_or(DimensionError::NotOpen)?;
        orders.answers.commands.entity(label).try_insert(autosave);
        Ok(match &self.save {
            None => Progress::Answered(Ok(DimensionOutcome::Done)),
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
    ) -> Result<Progress, DimensionError> {
        let settings = open.and_then(|label| self.settings.get(label).ok());
        if open_at_start == OpenAtStart::Yes
            && settings.is_some_and(|(storage, _)| !storage.is_saved())
        {
            return Err(DimensionError::NoFileToOpenAtStart);
        }
        let save = self.save.as_ref().ok_or(DimensionError::NoWriteRight)?;
        Ok(match (open_at_start, settings) {
            (OpenAtStart::No, _) => orders.change_start_list(&save.0, key, StartListChange::Remove),
            (OpenAtStart::Yes, Some((_, &autosave))) => orders.change_start_list(
                &save.0,
                key,
                StartListChange::Put(StartDimension { autosave }),
            ),
            (OpenAtStart::Yes, None) => {
                let sources = self.sources(key)?;
                let update = orders.start_list.update(
                    save.0.clone(),
                    key.clone(),
                    StartListChange::PutIfAbsent,
                );
                Progress::Running(OrderStep::Reading(IoTaskPool::get().spawn(async move {
                    sources.check_saved()?;
                    update.write().await?;
                    Ok(DimensionOutcome::Done)
                })))
            }
        })
    }

    fn check_deletion(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        open: Option<Entity>,
    ) -> Result<Progress, DimensionError> {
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
        let folder = region_dir(&save.0, key)
            .and_then(|regions| regions.parent().map(Path::to_owned))
            .ok_or(DimensionError::OutsideSave)?;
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
        Ok(Progress::Running(OrderStep::CheckingDeletion(
            IoTaskPool::get().spawn(async move {
                DimensionDeletion::check(world, folder, &dimension, &listed, &registries)
            }),
        )))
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
        let access = match self.save {
            Some(_) => WorldAccess::Write,
            None => WorldAccess::Read,
        };
        Ok(DimensionSources {
            dimension: key.clone(),
            world: self.source.as_ref().map(|source| WorldFolder {
                path: source.0.clone(),
                access,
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
            if !template.storage.is_saved() {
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
