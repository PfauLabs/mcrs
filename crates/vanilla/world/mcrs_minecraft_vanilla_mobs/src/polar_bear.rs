use bevy_app::App;
use bevy_app::Plugin;
use mcrs_minecraft_engine_mob_ai::KindMindPlugin;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_ENVIRONMENTAL_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_vanilla_mob_goals::IdleGoal;
use mcrs_minecraft_vanilla_mob_goals::PANIC;
use mcrs_minecraft_vanilla_mob_goals::WalkValue;
use mcrs_minecraft_vanilla_mob_goals::float_goal;

use crate::farm_animal_goals::AFLOAT_PATH_FLAGS;
use crate::farm_animal_goals::Habit;
use crate::farm_animal_goals::PanicCauses;
use crate::farm_animal_goals::PanickingGoals;
use crate::farm_animal_goals::land_animal_path_costs;

const WALK: WalkValue = WalkValue::PreferGrass;

const IDLE_GOALS: [IdleGoal; 3] = [
    IdleGoal::PlainStroll {
        speed: 1.0,
        walk: WALK,
    },
    IdleGoal::LookAtPlayer { range: 6.0 },
    IdleGoal::LookAround,
];

const POLAR_BEAR: Habit = Habit {
    walk: WALK,
    goals: [
        float_goal(0),
        KeyedGoal::new(PANIC, GoalList::Action, 1, ControlFlags::MOVE),
        IDLE_GOALS[0].keyed(5),
        IDLE_GOALS[1].keyed(6),
        IDLE_GOALS[2].keyed(7),
    ],
    idle_goals: IDLE_GOALS,
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct EnvironmentalPanicCauses;

impl PanicCauses for EnvironmentalPanicCauses {
    const TAG: TagKey<'static, DamageType> = PANIC_ENVIRONMENTAL_CAUSES;
}

pub struct PolarBearPlugin;

impl Plugin for PolarBearPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            KindMindPlugin::<kind::PolarBear, _>::new(
                || PanickingGoals::<EnvironmentalPanicCauses>::with_habit(2.0, &POLAR_BEAR),
                land_animal_path_costs,
            )
            .with_path_flags(AFLOAT_PATH_FLAGS),
        );
    }
}
