use std::hash::{DefaultHasher, Hash, Hasher};

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::query::{With, Without};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::run_once;
use bevy_ecs::system::{Commands, Local, Query, Res};
use glam::DVec3;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, EntityBirths};
use mcrs_minecraft_engine_entity_data::CustomName;
use mcrs_minecraft_engine_entity_motion::{BodyStart, mob_body};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_key::{BirthSequences, BirthSource};
use mcrs_minecraft_entity_kind::kind::IronGolem;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::{AiRules, GoalWorld, MobAi, PlayerRow, PlayerRows, Turn};
use mcrs_minecraft_mob_view::{Intents, LookIntent};
use mcrs_minecraft_text::IntoText;

const LOOK_RANGE: f64 = 8.0;
// The AI runs in each second tick, so one look lasts until the next.
const LOOK_HOLD: u8 = 2;

static RULES: AiRules = AiRules {
    idle_reset_range: 32.0,
};

/// Spawns an iron golem with an AI of its own at `post`, in each dimension world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GuardPlugin {
    pub(crate) post: DVec3,
}

impl Plugin for GuardPlugin {
    fn build(&self, app: &mut App) {
        app.add_dimension_plugin(MobAiPlugin::new(guard_ai, PANIC_CAUSES));
        app.add_dimension_plugin(DimensionGuardPlugin { post: self.post });
    }
}

#[derive(Clone, Copy)]
struct DimensionGuardPlugin {
    post: DVec3,
}

impl Plugin for DimensionGuardPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Post(self.post)).add_systems(
            FixedUpdate,
            spawn_guard.run_if(run_once).in_set(TickSet::Simulate),
        );
        app.add_observer(refuse_other_golems);
    }
}

/// Marks the mob that the plugin owns.
#[derive(Component)]
struct Guard;

#[derive(Resource)]
struct Post(DVec3);

fn spawn_guard(
    mut commands: Commands,
    post: Res<Post>,
    births: EntityBirths,
    mut sequences: Local<BirthSequences>,
) {
    let mut hasher = DefaultHasher::new();
    "mcrs_minecraft_guard".hash(&mut hasher);
    let source = BirthSource::Plugin(hasher.finish());
    let uuid = births.born(&source, sequences.next(births.tick(), &source));

    let guard = commands
        .spawn((
            IronGolem,
            Mob::default(),
            mob_body(uuid, BodyStart::at(post.0)),
            Guard,
        ))
        .id();
    // An observer of another plugin can remove the mob at once, so this is a `try_insert`.
    commands
        .entity(guard)
        .try_insert(CustomName(Some("Guard".into_text())));
    bevy_log::info!("the guard {guard} is spawned");
}

/// Cancels each spawn of an iron golem that is not a guard. The golem has no network id yet, so no
/// viewer sees it.
fn refuse_other_golems(
    spawn: On<Add<Mob>>,
    golems: Query<(), (With<IronGolem>, Without<Guard>)>,
    mut commands: Commands,
) {
    if golems.contains(spawn.entity) {
        commands.entity(spawn.entity).despawn();
    }
}

fn guard_ai(entity_type: EntityType) -> Option<GuardAi> {
    (entity_type == EntityType::IronGolem).then_some(GuardAi)
}

/// Looks at the nearest player, and does nothing else.
#[derive(Clone, Copy)]
struct GuardAi;

impl MobAi for GuardAi {
    fn rules(&self) -> &'static AiRules {
        &RULES
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, _: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        let distance = |row: &PlayerRow| row.position.distance(turn.view.position);
        let nearest = turn
            .players
            .players()
            .filter(|row| row.is_qualified() && distance(row) <= LOOK_RANGE)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        if let Some(player) = nearest {
            intents.look = Some(LookIntent::At {
                point: player.eye(),
                turn_speed: None,
                pitch_limit: None,
                hold: LOOK_HOLD,
            });
        }
    }
}
