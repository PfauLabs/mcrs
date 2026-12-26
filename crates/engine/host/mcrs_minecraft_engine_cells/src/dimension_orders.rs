use std::collections::BTreeSet;
use std::mem;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{IoTaskPool, Task};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{DimensionList, RunningDimensions, WorldSave, WorldSource};
use mcrs_minecraft_engine_dimensions::{
    DimSpawnMode, DimSpawnQueue, DimSpawnRequest, DimensionAction, DimensionAnswer, DimensionError,
    DimensionGenerators, DimensionOrder, DimensionOrders, DimensionOutcome, DimensionStorage,
    DimensionTemplate, GeneratorTypes, OpenAtStart,
};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_region_disk::region_dir;
use mcrs_minecraft_registries::{CurrentRegistries, Resolver};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, read_dimension_file, read_start_dimensions};
use mcrs_minecraft_world_preset::DimensionRecipe;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use tracing::{error, warn};

use crate::dim_cells::DimCells;
use crate::dim_opening::{AskedOpening, EndedOpening, OpeningCause, Openings};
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

struct CalledOrder {
    caller: Option<CallingDimension>,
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
        caller: Some(caller.clone()),
        order,
    });
    if let Some(mut orders) = host.get_resource_mut::<CalledOrders>() {
        orders.arrived.extend(called);
    }
}

#[derive(SystemParam)]
pub(crate) struct DimensionHost<'w> {
    running: Res<'w, RunningDimensions>,
    queue: Option<Res<'w, DimSpawnQueue>>,
    registries: Option<Res<'w, CurrentRegistries>>,
    generators: Option<Res<'w, GeneratorTypes>>,
    listed: Option<(Res<'w, DimensionList>, Res<'w, DimensionGenerators>)>,
    source: Option<Res<'w, WorldSource>>,
    save: Option<Res<'w, WorldSave>>,
    seed: Option<Res<'w, WorldSeed>>,
    structures: Option<Res<'w, StructureGeneration>>,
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

enum OrderStep {
    Reading(Task<Result<DimensionOutcome, DimensionError>>),
    Resolving(Task<Result<ResolvedDimension, DimensionError>>),
    Claiming(Box<ResolvedDimension>),
    Locking(
        Box<ResolvedDimension>,
        Task<Result<Vec<TakenLock>, SaveError>>,
    ),
    Opening(DimensionOutcome),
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
    commands: Commands<'w, 's>,
}

impl OrderAnswers<'_, '_> {
    fn send(&mut self, called: CalledOrder, result: Result<DimensionOutcome, DimensionError>) {
        let CalledOrder { caller, order } = called;
        if let Err(error) = &result {
            error!(dimension = %order.key, %error, "an order for a dimension failed");
        }
        let answer = DimensionAnswer {
            request: order.request,
            key: order.key,
            result,
        };
        match caller {
            None => self
                .commands
                .queue(move |world: &mut World| answer.deliver(world)),
            Some(caller) => self.cells.deliver_dimension_answer(caller.label, answer),
        }
    }
}

pub(crate) fn carry_out_orders(
    dimensions: DimensionHost,
    openings: Res<Openings>,
    mut called: ResMut<CalledOrders>,
    mut orders: ResMut<DimensionOrders>,
    mut running: ResMut<RunningOrders>,
    mut answers: OrderAnswers,
) {
    let CalledOrders { arrived, held } = &mut *called;
    arrived.extend(orders.0.drain(..).map(|order| CalledOrder {
        caller: None,
        order,
    }));
    arrived.sort_by(|left, right| left.caller.cmp(&right.caller));
    held.append(arrived);
    for called in mem::take(held) {
        let key = &called.order.key;
        if running.holds(key) || openings.opens(key) || dimensions.queues(key) {
            held.push(called);
            continue;
        }
        match dimensions.carry_out(&called.order) {
            Progress::Answered(result) => answers.send(called, result),
            Progress::Running(step) => running.orders.push(RunningOrder { called, step }),
        }
    }
}

pub(crate) fn advance_orders(
    mut running: ResMut<RunningOrders>,
    mut opening: OpeningOrders,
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
                    opening.claim_folder(key, Box::new(resolved))
                }
            },
            OrderStep::Claiming(resolved) => opening.claim_folder(key, resolved),
            OrderStep::Locking(resolved, mut task) => match check_ready(&mut task) {
                None => Progress::Running(OrderStep::Locking(resolved, task)),
                Some(Ok(taken)) => {
                    opening.claims.hold(taken);
                    opening.open(key, *resolved)
                }
                Some(Err(error)) => {
                    opening.claims.release_failed(key);
                    Progress::Answered(Err(error.into()))
                }
            },
            step @ OrderStep::Opening(_) => Progress::Running(step),
        };
        match progress {
            Progress::Answered(result) => answers.send(called, result),
            Progress::Running(step) => running.orders.push(RunningOrder { called, step }),
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct OpeningOrders<'w> {
    open: Res<'w, RunningDimensions>,
    openings: ResMut<'w, Openings>,
    claims: ResMut<'w, FolderClaims>,
}

impl OpeningOrders<'_> {
    fn claim_folder(
        &mut self,
        key: &ResourceKeyBuf<Dimension>,
        resolved: Box<ResolvedDimension>,
    ) -> Progress {
        let Some(folder) = &resolved.folder else {
            return self.open(key, *resolved);
        };
        match self.claims.claim(key, folder) {
            Ok(Claimed::Locked) => self.open(key, *resolved),
            Ok(Claimed::ToLock(folders)) => Progress::Running(OrderStep::Locking(
                resolved,
                IoTaskPool::get().spawn(async move { folders.lock() }),
            )),
            Ok(Claimed::AfterAnotherLock) => Progress::Running(OrderStep::Claiming(resolved)),
            Err(error) => Progress::Answered(Err(error)),
        }
    }

    fn open(&mut self, key: &ResourceKeyBuf<Dimension>, resolved: ResolvedDimension) -> Progress {
        if self.openings.opens(key) || self.open.iter().any(|open| open.key == *key) {
            self.claims.release_failed(key);
            return Progress::Answered(Err(DimensionError::Open));
        }
        let ResolvedDimension {
            recipe,
            storage,
            autosave,
            new_file,
            outcome,
            ..
        } = resolved;
        self.openings.ask(AskedOpening {
            cause: OpeningCause::Order,
            request: DimSpawnRequest {
                dimension: key.clone(),
                recipe,
                storage,
                autosave,
                mode: DimSpawnMode::Background,
            },
            new_file,
        });
        Progress::Running(OrderStep::Opening(outcome))
    }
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
                let failure = error.to_string();
                if let Some((order, _)) = own {
                    answers.send(order, Err(error));
                }
                for order in called.take_openings_of(&dimension) {
                    answers.send(order, Err(DimensionError::EarlierOpening(failure.clone())));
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

impl DimensionHost<'_> {
    fn carry_out(&self, order: &DimensionOrder) -> Progress {
        let key = &order.key;
        let is_open = self.is_open(key);
        let opening = match &order.action {
            DimensionAction::Create(_) if is_open => Err(DimensionError::Open),
            DimensionAction::Open | DimensionAction::OpenOrCreate(_) if is_open => {
                return Progress::Answered(Ok(DimensionOutcome::AlreadyOpen));
            }
            DimensionAction::Create(template) => self.asked(key, template).map(OpeningAsk::Create),
            DimensionAction::OpenOrCreate(template) => {
                self.asked(key, template).map(OpeningAsk::OpenOrCreate)
            }
            DimensionAction::Open => Ok(OpeningAsk::Open),
            DimensionAction::Delete => return self.read_recipe(key),
            DimensionAction::SetOpenAtStart(_) => return self.read_start(),
            DimensionAction::Save
            | DimensionAction::Evict
            | DimensionAction::Close
            | DimensionAction::SetAutosave(_) => {
                return Progress::Answered(Err(if is_open {
                    DimensionError::NotCarriedOut
                } else {
                    DimensionError::NotOpen
                }));
            }
        };
        match opening.and_then(|ask| Ok((ask, self.sources(key)?))) {
            Ok((ask, sources)) => Progress::Running(OrderStep::Resolving(
                IoTaskPool::get().spawn(async move { sources.resolve(ask) }),
            )),
            Err(error) => Progress::Answered(Err(error)),
        }
    }

    fn is_open(&self, key: &ResourceKeyBuf<Dimension>) -> bool {
        self.running.iter().any(|open| open.key == *key)
    }

    fn queues(&self, key: &ResourceKeyBuf<Dimension>) -> bool {
        self.queue
            .as_ref()
            .is_some_and(|queue| queue.0.iter().any(|request| request.dimension == *key))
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
                .listed
                .as_ref()
                .and_then(|(list, generators)| generators.get(list, key))
                .cloned(),
            registries: (**registries).clone(),
            generators: self.generators.as_deref().cloned().unwrap_or_default(),
        })
    }

    fn asked(
        &self,
        key: &ResourceKeyBuf<Dimension>,
        template: &DimensionTemplate,
    ) -> Result<AskedDimension, DimensionError> {
        let recipe = self.recipe_of(template)?;
        if template.open_at_start == OpenAtStart::Yes {
            if let DimensionStorage::ReadOnly(_) | DimensionStorage::Memory = template.storage {
                return Err(DimensionError::NoFileToOpenAtStart);
            }
            if self.source.is_some() && self.save.is_none() {
                return Err(DimensionError::NoWriteRight);
            }
            warn!(
                dimension = %key,
                "the engine does not write the start list yet; the dimension stays closed at the next start"
            );
        }
        Ok(AskedDimension {
            recipe,
            storage: template.storage.clone(),
            autosave: template.autosave,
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

    fn read_recipe(&self, key: &ResourceKeyBuf<Dimension>) -> Progress {
        let Some(registries) = self.registries.as_deref().cloned() else {
            return Progress::Answered(Err(DimensionError::NoRegistries));
        };
        let Some(world) = &self.source else {
            return Progress::Answered(Err(DimensionError::NoRecipe));
        };
        let Some(regions) = region_dir(&world.0, key) else {
            return Progress::Answered(Err(DimensionError::OutsideSave));
        };
        Progress::Running(OrderStep::Reading(IoTaskPool::get().spawn(async move {
            let folder = regions.parent().ok_or(DimensionError::OutsideSave)?;
            read_dimension_file(folder, &registries).map_err(|error| match error {
                SaveError::Missing { .. } => DimensionError::NoRecipe,
                error => DimensionError::Save(error),
            })?;
            Err(DimensionError::NotCarriedOut)
        })))
    }

    fn read_start(&self) -> Progress {
        let Some(world) = self.source.as_ref().map(|world| world.0.clone()) else {
            return Progress::Answered(Err(DimensionError::NotCarriedOut));
        };
        Progress::Running(OrderStep::Reading(IoTaskPool::get().spawn(async move {
            read_start_dimensions(&world)?;
            Err(DimensionError::NotCarriedOut)
        })))
    }
}
