use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_goals::GoalList;
use mcrs_minecraft_goals::GoalRefusal;
use mcrs_minecraft_goals::GoalSpec;
use mcrs_minecraft_goals::GoalTicks;
use mcrs_minecraft_goals::Goals;
use mcrs_minecraft_goals::Interrupt;
use mcrs_minecraft_goals::KeyedGoal;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_view::ControlFlags;

#[derive(Debug, PartialEq)]
enum Event {
    Start(usize),
    Stop(usize),
    Tick(usize),
}

const NAMES: [&str; 4] = ["test:first", "test:second", "test:third", "test:fourth"];

struct Script {
    startable: Vec<bool>,
    events: Vec<Event>,
}

impl Script {
    fn new(count: usize) -> Self {
        Self {
            startable: vec![false; count],
            events: Vec::new(),
        }
    }
}

fn of_mind(specs: &[GoalSpec]) -> MobGoals {
    let keyed: Vec<KeyedGoal> = specs
        .iter()
        .zip(NAMES)
        .map(|(&spec, name)| KeyedGoal {
            key: GoalKey::new(name),
            spec,
            ticks: GoalTicks::InEvaluations,
        })
        .collect();
    of_keyed(&keyed)
}

fn of_keyed(keyed: &[KeyedGoal]) -> MobGoals {
    let mut goals = MobGoals::default();
    let mut refusals = Vec::new();
    goals.set_mind_goals(keyed, None, |refusal| refusals.push(refusal));
    assert_eq!(refusals, []);
    goals
}

fn running(goals: &MobGoals) -> Vec<bool> {
    goals.listed().map(|listed| listed.running).collect()
}

impl Goals for Script {
    fn can_start(&mut self, goal: usize) -> bool {
        self.startable.get(goal).copied().unwrap_or(false)
    }
    fn can_continue(&mut self, _: usize) -> bool {
        true
    }
    fn start(&mut self, goal: usize) {
        self.events.push(Event::Start(goal));
    }
    fn stop(&mut self, goal: usize) {
        self.events.push(Event::Stop(goal));
    }
    fn tick(&mut self, goal: usize) {
        self.events.push(Event::Tick(goal));
    }
}

#[test]
fn first_of_two_equal_goals_wins_and_the_second_never_interrupts_it() {
    let mut goals = of_mind(&[
        GoalSpec::new(GoalList::Action, 4, ControlFlags::MOVE),
        GoalSpec::new(GoalList::Action, 4, ControlFlags::MOVE),
    ]);
    let mut script = Script::new(2);
    script.startable = vec![true, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    goals.evaluate(&mut script, ControlFlags::empty());
    assert_eq!(
        script.events,
        [Event::Start(0), Event::Tick(0), Event::Tick(0)]
    );
    assert_eq!(running(&goals), [true, false]);
}

#[test]
fn only_a_running_every_tick_goal_ticks_between_evaluations() {
    let mut goals = of_keyed(&[
        KeyedGoal::new(
            GoalKey::new(NAMES[0]),
            GoalList::Action,
            4,
            ControlFlags::MOVE,
        ),
        KeyedGoal::new(
            GoalKey::new(NAMES[1]),
            GoalList::Action,
            4,
            ControlFlags::JUMP,
        )
        .every_tick(),
    ]);
    let mut script = Script::new(2);
    script.startable = vec![true, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    script.events.clear();
    goals.tick_between_evaluations(&mut script);
    assert_eq!(script.events, [Event::Tick(1)]);
}

#[test]
fn a_goal_of_one_list_does_not_hold_a_flag_of_the_other_list() {
    let mut goals = of_mind(&[
        GoalSpec::new(GoalList::Target, 4, ControlFlags::TARGET),
        GoalSpec::new(GoalList::Action, 4, ControlFlags::TARGET),
    ]);
    let mut script = Script::new(2);
    script.startable = vec![true, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    assert_eq!(running(&goals), [true, true]);
}

#[test]
fn a_smaller_priority_number_interrupts_after_the_stop_of_the_holder() {
    let mut goals = of_mind(&[
        GoalSpec::new(GoalList::Action, 1, ControlFlags::MOVE),
        GoalSpec::new(GoalList::Action, 6, ControlFlags::MOVE),
        GoalSpec::new(
            GoalList::Action,
            8,
            ControlFlags::MOVE.union(ControlFlags::LOOK),
        ),
        GoalSpec::new(GoalList::Action, 7, ControlFlags::LOOK),
    ]);
    let mut script = Script::new(4);
    script.startable = vec![false, false, true, false];
    goals.evaluate(&mut script, ControlFlags::empty());
    script.events.clear();

    script.startable = vec![true, true, false, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    assert_eq!(
        script.events,
        [
            Event::Stop(2),
            Event::Start(0),
            Event::Start(3),
            Event::Tick(0),
            Event::Tick(3)
        ],
        "the first goal stops the look-around and takes move; the stroll waits behind it; the look \
         goal takes the released look"
    );
    assert_eq!(running(&goals), [true, false, false, true]);
}

#[test]
fn a_goal_stopped_by_an_interrupt_keeps_its_other_flags_until_the_next_evaluation() {
    let mut goals = of_mind(&[
        GoalSpec::new(GoalList::Action, 1, ControlFlags::MOVE),
        GoalSpec::new(
            GoalList::Action,
            4,
            ControlFlags::MOVE.union(ControlFlags::LOOK),
        ),
        GoalSpec::new(GoalList::Action, 7, ControlFlags::LOOK),
    ]);
    let mut script = Script::new(3);
    script.startable = vec![false, true, false];
    goals.evaluate(&mut script, ControlFlags::empty());
    script.events.clear();

    script.startable = vec![true, false, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    assert_eq!(
        script.events,
        [Event::Stop(1), Event::Start(0), Event::Tick(0)],
        "the panic takes only move from the tempt; the tempt still names look, so the look goal \
         is not examined (GOAL-FRM-002)"
    );
    assert_eq!(running(&goals), [true, false, false]);

    script.events.clear();
    goals.evaluate(&mut script, ControlFlags::empty());
    assert_eq!(
        script.events,
        [Event::Start(2), Event::Tick(0), Event::Tick(2)]
    );
}

#[test]
fn a_refused_interrupt_and_a_disabled_flag_block_the_start() {
    let mut refusing = GoalSpec::new(GoalList::Action, 5, ControlFlags::MOVE);
    refusing.interrupt = Interrupt::Refused;
    let mut goals = of_mind(&[
        GoalSpec::new(GoalList::Action, 1, ControlFlags::MOVE),
        refusing,
    ]);
    let mut script = Script::new(2);
    script.startable = vec![false, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    script.startable = vec![true, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    assert_eq!(running(&goals), [false, true]);

    goals.evaluate(&mut script, ControlFlags::MOVE);
    assert_eq!(running(&goals), [false, false]);
    assert_eq!(script.events.last(), Some(&Event::Stop(1)));
}

#[test]
fn a_goal_with_no_flag_runs_beside_the_holders() {
    let mut goals = of_mind(&[
        GoalSpec::new(
            GoalList::Action,
            1,
            ControlFlags::MOVE.union(ControlFlags::LOOK),
        ),
        GoalSpec::new(GoalList::Action, 5, ControlFlags::empty()),
    ]);
    let mut script = Script::new(2);
    script.startable = vec![true, true];
    goals.evaluate(&mut script, ControlFlags::empty());
    assert_eq!(running(&goals), [true, true]);
}

#[test]
fn plg_001_the_goal_that_takes_a_name_second_gets_no_place() {
    let goal = |name: &'static str, priority| {
        KeyedGoal::new(
            GoalKey::new(name),
            GoalList::Action,
            priority,
            ControlFlags::MOVE,
        )
    };
    let first = goal("test:first", 1);
    let taken = goal("test:taken", 2);
    let last = goal("test:last", 3);
    let listed = |goals: &MobGoals| goals.listed().map(|listed| listed.goal).collect::<Vec<_>>();
    for plugin_first in [false, true] {
        let mut goals = MobGoals::default();
        let mut refusals = Vec::new();
        if plugin_first {
            goals.insert_system_goal(taken, 0).unwrap();
        }
        goals.set_mind_goals(&[first, taken, last], None, |refusal| {
            refusals.push(refusal);
        });
        if !plugin_first {
            refusals.extend(goals.insert_system_goal(taken, 0).err());
        }
        assert_eq!(
            (refusals, listed(&goals)),
            (
                vec![GoalRefusal::NameTaken(taken.key)],
                vec![first, taken, last]
            ),
            "plugin first: {plugin_first}"
        );
    }
}
