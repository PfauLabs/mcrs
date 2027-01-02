use std::hash::{DefaultHasher, Hash, Hasher};

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_with_component, run_once};
use bevy_ecs::system::{Commands, Local, Query, Res};
use glam::DVec3;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, EntityBirths};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob::{AttackTarget, Mob};
use mcrs_minecraft_engine_mob_ai::{
    MindCommandsExt, MobAiPlugin, MobGoalAppExt, MobTargets, TargetAlert,
};
use mcrs_minecraft_engine_mob_navigation::MobSet;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_key::{BirthSource, EntityUuid};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::CustomName;
use mcrs_minecraft_goals::{GoalKey, GoalList, GoalSpec, MobGoals};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::{ControlFlags, OrderId, PathOrder, PathTarget, Progress};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_vanilla_mob_goals::STROLL;

use crate::unafraid_mind::UnafraidMind;

const FOLLOW_PLAYER: GoalKey = GoalKey::new("pets:follow_player");
// A smaller number wins: the panic of a pig has 1 and its stroll has 6.
const FOLLOW_PRIORITY: u8 = 3;
const WATCH_ZOMBIES: GoalKey = GoalKey::new("pets:watch_zombies");
const WATCH_PRIORITY: u8 = 1;
const WATCH_BLOCKS: f64 = 12.0;
const SEARCH_TICKS: u32 = 10;
const NEAR_BLOCKS: f64 = 4.0;
const REST_TICKS: u8 = 20;

/// Spawns four pigs in front of `origin`, in each dimension world.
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
        // A goal of the target list holds the attack target of the pet while it runs.
        .add_mob_goal::<Pet>(
            WATCH_ZOMBIES,
            GoalSpec::new(GoalList::Target, WATCH_PRIORITY, ControlFlags::TARGET),
        )
        // No type gets this mind by itself. `set_mind` gives it to one mob.
        .add_plugins(MobAiPlugin::<UnafraidMind>::default())
        .insert_resource(Origin(self.origin))
        .add_systems(
            FixedUpdate,
            spawn_pigs.run_if(run_once).in_set(TickSet::DomainInput),
        )
        // The set of the systems that give orders to mobs.
        .add_systems(
            FixedUpdate,
            (follow_player, watch_zombies.run_if(search_is_due))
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

fn spawn_pigs(mut commands: Commands, origin: Res<Origin>, mut births: EntityBirths) {
    let mut hasher = DefaultHasher::new();
    "mcrs_minecraft_pets".hash(&mut hasher);
    let source = BirthSource::Plugin(hasher.finish());
    let mut pig = |name: &str, x: f64| {
        (
            Mob,
            EntityType::Pig,
            births.born(&source),
            Transform {
                translation: origin.0 + DVec3::new(x, 0.0, 4.0),
                ..Transform::IDENTITY
            },
            CustomName(Some(Text::plain(name.to_owned()))),
        )
    };
    // The pigs differ only by what follows the spawn.
    commands.spawn((pig("Pet", 0.0), Pet::default()));
    // The other goals of the pig stay, for example the look at a player.
    commands.spawn(pig("Stays", -3.0)).remove_goal(STROLL);
    commands.spawn(pig("Ordinary", 3.0));
    commands
        .spawn(pig("Unafraid", 6.0))
        .set_mind(UnafraidMind::default());
}

fn follow_player(
    players: Query<(&Transform, &EntityUuid), With<Player>>,
    mut pets: Query<(&mut Pet, &Transform, &mut MobGoals, &mut Navigation)>,
) {
    for (mut pet, transform, mut goals, mut navigation) in &mut pets {
        let position = transform.translation;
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

// A search passes over the entities near the pet. The caller chooses how often it pays that.
fn search_is_due(mut ticks: Local<u32>) -> bool {
    *ticks = (*ticks + 1) % SEARCH_TICKS;
    *ticks == 0
}

// The pet holds the nearest zombie that it sees as its attack target. While it holds it, it
// alerts the other pigs at each search. A pig has no attack, so only the debug screen of the
// goals shows that the watch runs.
fn watch_zombies(
    mut targets: MobTargets,
    mut pets: Query<(Entity, Option<&AttackTarget>, &mut MobGoals), With<Pet>>,
    mut alerts: MessageWriter<TargetAlert>,
) {
    for (mob, target, mut goals) in &mut pets {
        // The condition of the plugin comes on top of the rules of a vanilla target: the pet
        // ignores a zombie that already hunts.
        let zombie = targets.nearest(mob, &[EntityType::Zombie], WATCH_BLOCKS, |_, zombie| {
            zombie.attack_target.is_none()
        });
        // The engine takes this target while the goal runs, and clears it when the goal stops.
        goals.want_target(WATCH_ZOMBIES, zombie);
        if let Some(attacker) = zombie
            && target.is_some_and(|target| target.get() == attacker)
        {
            alerts.write(TargetAlert {
                mob,
                attacker,
                range: WATCH_BLOCKS,
            });
        }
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
