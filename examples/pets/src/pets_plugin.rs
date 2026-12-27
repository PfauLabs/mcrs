use std::hash::{DefaultHasher, Hash, Hasher};

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message, run_once};
use bevy_ecs::system::{Commands, Local, Query, Res};
use glam::DVec3;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, EntityBirths};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_motion::Body;
use mcrs_minecraft_engine_mob::{MobExtras, MobSpawnRequest, MobSpawned, SpawnSetup};
use mcrs_minecraft_engine_mob_ai::{MindCommandsExt, MobGoalAppExt};
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::{GoalKey, GoalList, GoalSpec, MobGoals};
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::{ControlFlags, OrderId, PathOrder, PathTarget, Progress};
use mcrs_minecraft_vanilla_mob_ai::STROLL;

const FOLLOW_PLAYER: GoalKey = GoalKey::new("pets:follow_player");
// A smaller number wins: the panic of a pig has 1 and its stroll has 6.
const FOLLOW_PRIORITY: u8 = 3;
const NEAR_BLOCKS: f64 = 4.0;
const REST_TICKS: u8 = 20;

/// Spawns three pigs in front of `origin`, in each dimension world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PetsPlugin {
    pub(crate) origin: DVec3,
}

impl Plugin for PetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(DimensionPetsPlugin {
            origin: self.origin,
        });
    }
}

#[derive(Clone, Copy)]
struct DimensionPetsPlugin {
    origin: DVec3,
}

impl Plugin for DimensionPetsPlugin {
    fn build(&self, app: &mut App) {
        // Register the goal once. Each mob that gets a `Pet` gets the goal, and loses it
        // with the component.
        app.add_mob_goal::<Pet>(
            FOLLOW_PLAYER,
            GoalSpec::new(GoalList::Action, FOLLOW_PRIORITY, ControlFlags::MOVE),
        )
        .add_message::<MobSpawned>()
        .insert_resource(Origin(self.origin))
        .add_systems(
            FixedUpdate,
            (
                spawn_pigs.run_if(run_once),
                give_roles.run_if(on_message::<MobSpawned>),
            )
                .in_set(TickSet::Simulate),
        )
        // The set of the systems that give orders to mobs.
        .add_systems(
            FixedUpdate,
            follow_player
                .in_set(MobSet::Order)
                .run_if(any_with_component::<Pet>),
        );
    }
}

#[derive(Component, Clone, Copy, Default, PartialEq)]
struct Pet {
    walk: Option<OrderId>,
    rest: u8,
}

#[derive(Resource)]
struct Origin(DVec3);

#[derive(Resource)]
struct Roles {
    pet: EntityUuid,
    stays: EntityUuid,
}

fn spawn_pigs(
    mut commands: Commands,
    origin: Res<Origin>,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
    mut requests: MessageWriter<MobSpawnRequest>,
) {
    let mut hasher = DefaultHasher::new();
    "mcrs_minecraft_pets".hash(&mut hasher);
    let source = BirthSource::Plugin(hasher.finish());
    let mut spawn = |name: &str, x: f64| {
        let uuid = births.born(&source, sequences.next(births.tick(), &source));
        requests.write(MobSpawnRequest {
            entity_type: EntityType::Pig,
            position: origin.0 + DVec3::new(x, 0.0, 4.0),
            uuid: uuid.as_u128(),
            // No random looks, so that the three pigs differ only by their goals.
            setup: SpawnSetup::None,
            extras: MobExtras {
                custom_name: Some(name.to_owned()),
                ..MobExtras::default()
            },
        });
        uuid
    };
    let pet = spawn("Pet", 0.0);
    let stays = spawn("Stays", -3.0);
    spawn("Ordinary", 3.0);
    commands.insert_resource(Roles { pet, stays });
}

// The request has no `Entity` yet, so the roles go on the mob when it exists.
fn give_roles(
    mut commands: Commands,
    mut spawned: MessageReader<MobSpawned>,
    roles: Option<Res<Roles>>,
    uuids: Query<&EntityUuid>,
) {
    let Some(roles) = roles else {
        return;
    };
    for &MobSpawned { entity } in spawned.read() {
        let Ok(&uuid) = uuids.get(entity) else {
            continue;
        };
        let mut mob = commands.entity(entity);
        if uuid == roles.pet {
            mob.insert(Pet::default());
        } else if uuid == roles.stays {
            // The other goals of the pig stay, for example the look at a player.
            mob.remove_goal(STROLL);
        }
        bevy_log::info!("a pig is spawned: {entity}");
    }
}

fn follow_player(
    players: Query<(&Transform, &EntityUuid), With<Player>>,
    mut pets: Query<(&mut Pet, &Body, &mut MobGoals, &mut Navigation)>,
) {
    for (mut pet, body, mut goals, mut navigation) in &mut pets {
        let position = body.state().position;
        let far = players
            .iter()
            .map(|(at, &uuid)| (at.translation.distance(position), uuid))
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .filter(|&(distance, _)| distance > NEAR_BLOCKS)
            .map(|(_, uuid)| uuid);
        let next = follow(*pet, far, &mut goals, &mut navigation);
        pet.set_if_neq(next);
    }
}

/// Drives the goal of one pet for one tick. `far` is the player to walk to.
fn follow(
    mut pet: Pet,
    far: Option<EntityUuid>,
    goals: &mut MobGoals,
    navigation: &mut Navigation,
) -> Pet {
    let progress = pet.walk.map(|walk| navigation.progress(walk));
    match progress {
        Some(Progress::Arrived) if far.is_none() => pet.walk = None,
        // A player who flies above the pet is still far when the pet arrives.
        Some(Progress::Arrived | Progress::Unreachable(_) | Progress::Stuck) => {
            pet.walk = None;
            pet.rest = REST_TICKS;
        }
        _ => {}
    }
    let player = far.filter(|_| pet.rest == 0);
    pet.rest = pet.rest.saturating_sub(1);

    // The wish: the goal starts when no goal of a higher priority holds its flags.
    goals.want(FOLLOW_PLAYER, player.is_some());
    if let Some(player) = player
        && progress != Some(Progress::Running)
    {
        // `go` gives `None` while the goal does not run.
        let order = PathOrder::to(PathTarget::Entity(player));
        pet.walk = goals.go(FOLLOW_PLAYER, navigation, order);
    }
    pet
}
