use bevy_ecs::change_detection::Mut;
use bevy_ecs::component::Component;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Command;
use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use core::any::type_name;
use core::marker::PhantomData;
use mcrs_minecraft_damage::HurtBy;
use mcrs_minecraft_engine_entity_motion::Travel;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_goals::GoalRefusal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_ai::AngerDuration;
use mcrs_minecraft_mob_ai::MobAi;
use mcrs_minecraft_mob_control::MobControl;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::LookIntent;
use mcrs_minecraft_motion_state::TravelState;

use crate::MobAiState;
use crate::ai_memory::AiMemory;
use crate::no_mind::NoMind;

pub trait MindCommandsExt {
    fn set_mind<A: MobAi + Send + Sync + 'static>(&mut self, mind: A) -> &mut Self;

    fn set_default_mind<A: MobAi + Send + Sync + 'static>(&mut self, mind: A) -> &mut Self;

    fn clear_mind(&mut self) -> &mut Self;

    fn remove_goal(&mut self, key: GoalKey) -> &mut Self;

    fn restore_goal(&mut self, key: GoalKey) -> &mut Self;

    fn calm(&mut self) -> &mut Self;
}

impl MindCommandsExt for EntityCommands<'_> {
    fn set_mind<A: MobAi + Send + Sync + 'static>(&mut self, mind: A) -> &mut Self {
        self.queue(move |mut mob: EntityWorldMut| {
            if runs_mind::<A>(&mob) {
                give_mind(&mut mob, Claim::Mob, mind);
            }
        })
    }

    fn set_default_mind<A: MobAi + Send + Sync + 'static>(&mut self, mind: A) -> &mut Self {
        self.queue(move |mut mob: EntityWorldMut| {
            if runs_mind::<A>(&mob) {
                give_default_mind(&mut mob, mind);
            }
        })
    }

    fn clear_mind(&mut self) -> &mut Self {
        self.queue(|mut mob: EntityWorldMut| give_mind(&mut mob, Claim::Mob, NoMind))
    }

    fn remove_goal(&mut self, key: GoalKey) -> &mut Self {
        self.queue(move |mut mob: EntityWorldMut| edit_goals(&mut mob, |goals| goals.remove(key)))
    }

    fn restore_goal(&mut self, key: GoalKey) -> &mut Self {
        self.queue(move |mut mob: EntityWorldMut| edit_goals(&mut mob, |goals| goals.restore(key)))
    }

    fn calm(&mut self) -> &mut Self {
        self.queue(|mob: EntityWorldMut| calm_mob(mob, TargetCause::Plugin))
    }
}

pub(crate) fn calm_mob(mut mob: EntityWorldMut, cause: TargetCause) {
    if mob
        .get::<Anger>()
        .is_some_and(|anger| *anger != Anger::default())
    {
        mob.insert(Anger::default());
    }
    drop_grudge(mob, cause);
}

pub(crate) fn drop_grudge(mut mob: EntityWorldMut, cause: TargetCause) {
    mob.remove::<HurtBy>();
    let request = AttackTargetRequest {
        mob: mob.id(),
        target: None,
        expected: ExpectedTarget::Any,
        cause,
    };
    mob.world_scope(|world| request.apply(world));
}

pub(crate) fn edit_goals(mob: &mut EntityWorldMut, edit: impl FnOnce(&mut MobGoals)) {
    mob.insert_if_new(MobGoals::default());
    if let Some(goals) = mob.get_mut::<MobGoals>() {
        edit(goals.into_inner());
    }
}

#[derive(Resource)]
pub(crate) struct RunsMind<A: 'static>(pub(crate) PhantomData<fn() -> A>);

fn runs_mind<A: 'static>(mob: &EntityWorldMut) -> bool {
    let runs = mob.world().contains_resource::<RunsMind<A>>();
    if !runs {
        tracing::error!(
            mind = type_name::<A>(),
            "the mob keeps its mind: no MobAiPlugin runs the new one"
        );
    }
    runs
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Claim {
    Mob,
    Default,
    Goal,
}

#[derive(Component)]
struct MindClaim {
    claim: Claim,
    release: fn(&mut EntityWorldMut),
}

fn give_default_mind<A: MobAi + Send + Sync + 'static>(mob: &mut EntityWorldMut, mind: A) {
    if mob
        .get::<Travel>()
        .is_some_and(|travel| travel.state() == TravelState::Closed)
    {
        return;
    }
    if mob
        .get::<MindClaim>()
        .is_none_or(|held| Claim::Default < held.claim)
    {
        give_mind(mob, Claim::Default, mind);
    }
}

pub(crate) fn give_goal_mind(mob: &mut EntityWorldMut) {
    if !mob.contains::<MindClaim>() {
        give_mind(mob, Claim::Goal, NoMind);
    }
}

fn give_mind<A: MobAi + Send + Sync + 'static>(mob: &mut EntityWorldMut, claim: Claim, mind: A) {
    if let Some(control) = mob.get_mut::<MobControl>() {
        control.into_inner().look(&LookIntent::EndAround);
    }
    let replaces = mob
        .get::<MindClaim>()
        .is_some_and(|held| held.claim != Claim::Goal);
    if let Some(release) = mob.get::<MindClaim>().map(|held| held.release) {
        release(mob);
    }
    if replaces {
        mob.remove::<(Anger, AngerDuration)>();
    }
    mob.insert_if_new(MobGoals::default());
    if let Some(duration) = mind.anger() {
        mob.insert_if_new(Anger::default()).insert(duration);
    }
    if let Ok((mut goals, navigation)) =
        mob.get_components_mut::<(&mut MobGoals, Option<&mut Navigation>)>()
    {
        let navigation = navigation.map(Mut::into_inner);
        goals.set_mind_goals(mind.goals(), navigation, |refusal| match refusal {
            GoalRefusal::ListFull => tracing::error!(
                mind = type_name::<A>(),
                "the mob does not get each goal of its mind: its goal list is full"
            ),
            GoalRefusal::NameTaken(goal) => tracing::error!(
                mind = type_name::<A>(),
                goal = goal.name(),
                "the mob does not get the goal of its mind: a plugin goal has this name"
            ),
        });
    }
    mob.insert((
        AiMemory::default(),
        MobAiState(mind),
        MindClaim {
            claim,
            release: |mob| {
                mob.remove::<MobAiState<A>>();
            },
        },
    ))
    .insert_if_new(Navigation::default());
    if replaces {
        let request = AttackTargetRequest {
            mob: mob.id(),
            target: None,
            expected: ExpectedTarget::Any,
            cause: TargetCause::Mind,
        };
        mob.world_scope(|world| request.apply(world));
    }
}
