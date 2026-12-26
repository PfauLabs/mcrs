use std::mem;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::futures::check_ready;
use bevy_tasks::{IoTaskPool, Task};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{RunningDimensions, WorldSource};
use mcrs_minecraft_engine_dimensions::{
    DimensionAction, DimensionAnswer, DimensionError, DimensionOrder, DimensionOrders,
    DimensionOutcome, DimensionTemplate, GeneratorTypes,
};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_region_disk::region_dir;
use mcrs_minecraft_registries::{CurrentRegistries, Resolver};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_save::{SaveError, read_dimension_file, read_start_dimensions};
use mcrs_minecraft_world_preset::DimensionRecipe;
use tracing::error;

use crate::dim_cells::DimCells;
use crate::folder_claims::{ClaimedFolders, FolderClaims};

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
pub(crate) struct CalledOrders(Vec<CalledOrder>);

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
    if let Some(mut held) = host.get_resource_mut::<CalledOrders>() {
        held.0.extend(called);
    }
}

#[derive(SystemParam)]
pub(crate) struct DimensionHost<'w> {
    running: Res<'w, RunningDimensions>,
    registries: Option<Res<'w, CurrentRegistries>>,
    generators: Option<Res<'w, GeneratorTypes>>,
    world: Option<Res<'w, WorldSource>>,
    seed: Option<Res<'w, WorldSeed>>,
    claims: ResMut<'w, FolderClaims>,
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn orders_wait(called: Res<CalledOrders>, orders: Res<DimensionOrders>) -> bool {
    !called.0.is_empty() || !orders.0.is_empty()
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn orders_read_files(reading: Res<ReadingOrders>) -> bool {
    !reading.0.is_empty()
}

enum Progress {
    Answered(Result<DimensionOutcome, DimensionError>),
    Reading(Task<Result<DimensionOutcome, DimensionError>>),
}

struct ReadingOrder {
    called: CalledOrder,
    task: Task<Result<DimensionOutcome, DimensionError>>,
}

#[derive(Resource, Default)]
pub(crate) struct ReadingOrders(Vec<ReadingOrder>);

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
    mut dimensions: DimensionHost,
    mut called: ResMut<CalledOrders>,
    mut orders: ResMut<DimensionOrders>,
    mut reading: ResMut<ReadingOrders>,
    mut answers: OrderAnswers,
) {
    called.0.extend(orders.0.drain(..).map(|order| CalledOrder {
        caller: None,
        order,
    }));
    called
        .0
        .sort_by(|left, right| left.caller.cmp(&right.caller));
    for called in called.0.drain(..) {
        match dimensions.carry_out(&called.order) {
            Progress::Answered(result) => answers.send(called, result),
            Progress::Reading(task) => reading.0.push(ReadingOrder { called, task }),
        }
    }
}

pub(crate) fn answer_read_orders(
    mut reading: ResMut<ReadingOrders>,
    mut claims: ResMut<FolderClaims>,
    mut answers: OrderAnswers,
) {
    for ReadingOrder { called, mut task } in mem::take(&mut reading.0) {
        let Some(result) = check_ready(&mut task) else {
            reading.0.push(ReadingOrder { called, task });
            continue;
        };
        if let DimensionAction::Create(_) | DimensionAction::OpenOrCreate(_) = called.order.action {
            claims.release(&called.order.key);
        }
        answers.send(called, result);
    }
}

impl DimensionHost<'_> {
    fn carry_out(&mut self, order: &DimensionOrder) -> Progress {
        let key = &order.key;
        Progress::Answered(match &order.action {
            DimensionAction::Create(_) if self.is_open(key) => Err(DimensionError::Open),
            DimensionAction::Open | DimensionAction::OpenOrCreate(_) if self.is_open(key) => {
                Ok(DimensionOutcome::AlreadyOpen)
            }
            DimensionAction::Create(template) | DimensionAction::OpenOrCreate(template) => {
                match self.claim_template(key, template) {
                    Ok(Some(folders)) => return lock_folders(folders),
                    Ok(None) => Err(DimensionError::NotCarriedOut),
                    Err(error) => Err(error),
                }
            }
            DimensionAction::Open | DimensionAction::Delete => return self.read_recipe(key),
            DimensionAction::SetOpenAtStart(_) => return self.read_start(),
            DimensionAction::Save
            | DimensionAction::Evict
            | DimensionAction::Close
            | DimensionAction::SetAutosave(_) => {
                if self.is_open(key) {
                    Err(DimensionError::NotCarriedOut)
                } else {
                    Err(DimensionError::NotOpen)
                }
            }
        })
    }

    fn is_open(&self, key: &ResourceKeyBuf<Dimension>) -> bool {
        self.running.iter().any(|open| open.key == *key)
    }

    fn claim_template(
        &mut self,
        key: &ResourceKeyBuf<Dimension>,
        template: &DimensionTemplate,
    ) -> Result<Option<ClaimedFolders>, DimensionError> {
        self.recipe_of(template)?;
        let world = self.world.as_ref().map(|world| world.0.as_path());
        self.claims.claim(key, &template.storage, world)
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
        let seed = template
            .seed
            .or(self.seed.as_deref().copied())
            .unwrap_or_default();
        Ok(DimensionRecipe {
            dimension_type,
            generator: (row.read)(&generator)?,
            seed: seed.0.cast_signed(),
            structures: template.structures.unwrap_or_default(),
        })
    }

    fn read_recipe(&self, key: &ResourceKeyBuf<Dimension>) -> Progress {
        let Some(registries) = self.registries.as_deref().cloned() else {
            return Progress::Answered(Err(DimensionError::NoRegistries));
        };
        let Some(world) = &self.world else {
            return Progress::Answered(Err(DimensionError::NoRecipe));
        };
        let Some(regions) = region_dir(&world.0, key) else {
            return Progress::Answered(Err(DimensionError::OutsideSave));
        };
        Progress::Reading(IoTaskPool::get().spawn(async move {
            let folder = regions.parent().ok_or(DimensionError::OutsideSave)?;
            read_dimension_file(folder, &registries).map_err(|error| match error {
                SaveError::Missing { .. } => DimensionError::NoRecipe,
                error => DimensionError::Save(error),
            })?;
            Err(DimensionError::NotCarriedOut)
        }))
    }

    fn read_start(&self) -> Progress {
        let Some(world) = self.world.as_ref().map(|world| world.0.clone()) else {
            return Progress::Answered(Err(DimensionError::NotCarriedOut));
        };
        Progress::Reading(IoTaskPool::get().spawn(async move {
            read_start_dimensions(&world)?;
            Err(DimensionError::NotCarriedOut)
        }))
    }
}

fn lock_folders(folders: ClaimedFolders) -> Progress {
    Progress::Reading(IoTaskPool::get().spawn(async move {
        let _held = folders.lock()?;
        Err(DimensionError::NotCarriedOut)
    }))
}
