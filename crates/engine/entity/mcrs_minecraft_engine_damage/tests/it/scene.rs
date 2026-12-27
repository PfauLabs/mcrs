use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::LogLevel;
use bevy_ecs::schedule::MultiThreadedExecutor;
use bevy_ecs::schedule::ScheduleBuildSettings;
use bevy_ecs::schedule::SingleThreadedExecutor;
use bevy_ecs::system::Query;
use bevy_ecs::system::ResMut;
use bevy_ecs::system::SystemState;
use bevy_tasks::ComputeTaskPool;
use bevy_tasks::TaskPool;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_damage::CommandHits;
use mcrs_minecraft_engine_damage::Crowd;
use mcrs_minecraft_engine_damage::CrowdCounts;
use mcrs_minecraft_engine_damage::CrowdMember;
use mcrs_minecraft_engine_damage::DamagePlugin;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_damage::HitTarget;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::PendingHits;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::StepOutcome;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::WriterKey;
use mcrs_minecraft_resource_id::Id;

pub(crate) const ANY_DAMAGE: Id<DamageType> = Id::checked(0, 64).expect("an id");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Executor {
    Single,
    Multi,
}

pub(crate) fn app(executor: Executor) -> App {
    app_after(executor, ())
}

pub(crate) fn app_after<M>(executor: Executor, first: impl bevy_app::Plugins<M>) -> App {
    ComputeTaskPool::get_or_init(TaskPool::default);
    let mut app = App::new();
    app.add_plugins(first);
    app.configure_sets(
        FixedUpdate,
        (
            TickSet::DomainInput,
            TickSet::ClientInput,
            TickSet::Simulate,
            TickSet::WorldWrite,
            TickSet::Project,
            TickSet::Output,
        )
            .chain(),
    );
    app.add_plugins(DamagePlugin);
    app.init_resource::<GameRules>();
    app.init_resource::<PassHits>();
    app.add_systems(FixedUpdate, write_pass_hits.in_set(DamageSet::Collect));
    app.edit_schedule(FixedUpdate, |schedule| {
        match executor {
            Executor::Single => schedule.set_executor(SingleThreadedExecutor::default()),
            Executor::Multi => schedule.set_executor(MultiThreadedExecutor::default()),
        };
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..ScheduleBuildSettings::default()
        });
    });
    app
}

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Place(pub(crate) DVec3);

pub(crate) fn living(app: &mut App, uuid: u128, health: f32) -> Entity {
    let key = EntityUuid::from_u128(uuid);
    let place = Place(DVec3::new(0.5, 64.0, 0.5));
    let entity = (app.world_mut())
        .spawn((key, place, StepOutcome::default()))
        .id();
    with_health(app, entity, health);
    entity
}

pub(crate) fn with_health(app: &mut App, entity: Entity, health: f32) {
    with_initial_health(app, entity, InitialHealth::new(health));
}

pub(crate) fn with_initial_health(app: &mut App, entity: Entity, initial: InitialHealth) {
    let world = app.world_mut();
    spawn_health(world.commands().entity(entity), initial);
    world.flush();
}

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub(crate) target: Entity,
    pub(crate) hit: Hit,
    pub(crate) writer: WriterKey,
    pub(crate) position: Option<DVec3>,
    pub(crate) crowd: Option<CrowdHit>,
}

#[derive(Clone, Debug)]
pub(crate) struct CrowdHit {
    pub(crate) members: Vec<CrowdMember>,
    pub(crate) counts: CrowdCounts,
    pub(crate) limit: i64,
}

pub(crate) fn request(
    target: Entity,
    amount: f32,
    damage_type: Id<DamageType>,
    writer: WriterKey,
) -> Request {
    Request {
        target,
        hit: Hit::new(amount, DamageSource::of(damage_type)),
        writer,
        position: None,
        crowd: None,
    }
}

type Places<'w, 's> = Query<
    'w,
    's,
    (
        &'static EntityUuid,
        Option<&'static Place>,
        Option<&'static Transform>,
    ),
>;

fn hit_target(places: &Places, request: &Request) -> HitTarget {
    let (&key, place, transform) = places.get(request.target).expect("a hit target");
    let position = request.position.unwrap_or_else(|| {
        place
            .map(|place| place.0)
            .or(transform.map(|transform| transform.translation))
            .expect("a target with a position")
    });
    HitTarget {
        entity: request.target,
        key,
        position,
    }
}

fn push_to(pending: &mut PendingHits, places: &Places, request: &Request) {
    let target = hit_target(places, request);
    let crowd = request.crowd.as_ref().map(|crowd| Crowd {
        members: &crowd.members,
        counts: crowd.counts,
        limit: crowd.limit,
    });
    pending.push(target, request.writer, request.hit, crowd);
}

pub(crate) fn push(app: &mut App, request: Request) {
    let world = app.world_mut();
    let mut state = SystemState::<(ResMut<PendingHits>, Places)>::new(world);
    let (mut pending, places) = state.get_mut(world).expect("the hit queue exists");
    push_to(&mut pending, &places, &request);
}

pub(crate) fn push_command(app: &mut App, request: Request) {
    let world = app.world_mut();
    let mut state = SystemState::<(ResMut<CommandHits>, Places)>::new(world);
    let (mut hits, places) = state.get_mut(world).expect("the command hit list exists");
    hits.push(hit_target(&places, &request), request.writer, request.hit);
}

#[derive(Resource, Default)]
struct PassHits(Vec<Request>);

fn write_pass_hits(mut hits: ResMut<PassHits>, mut pending: ResMut<PendingHits>, places: Places) {
    for request in hits.0.drain(..) {
        push_to(&mut pending, &places, &request);
    }
}

pub(crate) fn push_in_pass(app: &mut App, request: Request) {
    app.world_mut().resource_mut::<PassHits>().0.push(request);
}

pub(crate) fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

pub(crate) fn health(app: &App, entity: Entity) -> Option<f32> {
    app.world()
        .get::<Health>(entity)
        .map(|health| health.state().health)
}

pub(crate) fn uuid(app: &App, entity: Entity) -> EntityUuid {
    app.world()
        .get::<EntityUuid>(entity)
        .copied()
        .expect("a living entity")
}

pub(crate) fn damaged(app: &App) -> Vec<Damaged> {
    app.world()
        .resource::<Messages<Damaged>>()
        .iter_current_update_messages()
        .copied()
        .collect()
}
