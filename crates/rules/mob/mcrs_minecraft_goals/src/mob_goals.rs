use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_mob_control::Navigation;
use mcrs_minecraft_mob_view::ControlFlags;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::LookIntent;
use mcrs_minecraft_mob_view::OrderId;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::PathOrder;
use mcrs_minecraft_mob_view::Progress;

use crate::GoalBody;
use crate::GoalEntry;
use crate::GoalKey;
use crate::GoalList;
use crate::GoalSpec;
use crate::GoalTicks;
use crate::Goals;
use crate::KeyedGoal;
use crate::Selector;
use crate::Wish;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct MobGoals {
    entries: Vec<GoalEntry>,
    removed: Vec<GoalKey>,
    selector: Selector,
    selection: Selection,
    mind_order: Option<OrderId>,
    taken: Option<EntityUuid>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TargetChange {
    pub release: Option<EntityUuid>,
    pub take: Option<EntityUuid>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Selection {
    #[default]
    Due,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GoalRefusal {
    ListFull,
    NameTaken(GoalKey),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListedGoal {
    pub goal: KeyedGoal,
    pub running: bool,
}

impl MobGoals {
    pub fn listed(&self) -> impl Iterator<Item = ListedGoal> {
        self.entries
            .iter()
            .enumerate()
            .map(|(at, entry)| (entry, self.selector.is_running(at)))
            .filter(|(entry, running)| {
                *running || !(entry.is_of_mind() && self.removed.contains(&entry.goal.key))
            })
            .map(|(entry, running)| ListedGoal {
                goal: entry.goal,
                running,
            })
    }

    pub fn set_mind_goals(
        &mut self,
        goals: &[KeyedGoal],
        navigation: Option<&mut Navigation>,
        mut refuse: impl FnMut(GoalRefusal),
    ) {
        if let Some(navigation) = navigation {
            self.end_mind_order(navigation);
        }
        self.mind_order = None;
        while let Some(at) = self.entries.iter().position(GoalEntry::is_of_mind) {
            self.take(at);
        }
        let mut after = 0;
        let listed = |list| {
            goals
                .iter()
                .enumerate()
                .filter(move |(_, goal)| goal.spec.list == list)
        };
        for (index, &goal) in listed(GoalList::Target).chain(listed(GoalList::Action)) {
            if self.system_goal(goal.key).is_some() {
                refuse(GoalRefusal::NameTaken(goal.key));
                continue;
            }
            let entry = GoalEntry {
                goal,
                body: GoalBody::Mind(index),
            };
            match self.insert(after, entry) {
                Ok(at) => after = at + 1,
                Err(refusal) => return refuse(refusal),
            }
        }
    }

    pub fn insert_system_goal(
        &mut self,
        goal: KeyedGoal,
        registration: u32,
    ) -> Result<(), GoalRefusal> {
        if self.system_goal(goal.key).is_some() {
            return Ok(());
        }
        if self.entries.iter().any(|entry| entry.goal.key == goal.key) {
            return Err(GoalRefusal::NameTaken(goal.key));
        }
        let entry = GoalEntry {
            goal,
            body: GoalBody::System {
                registration,
                wish: Wish::Idle,
                order: None,
            },
        };
        self.insert(0, entry).map(|_| ())
    }

    pub fn remove_system_goal(&mut self, key: GoalKey, navigation: Option<&mut Navigation>) {
        let Some(at) = self.system_goal(key) else {
            return;
        };
        if let Some(GoalEntry {
            body: GoalBody::System {
                order: Some(id), ..
            },
            ..
        }) = self.take(at)
            && let Some(navigation) = navigation
        {
            navigation.end(id);
        }
    }

    pub fn remove(&mut self, key: GoalKey) {
        if !self.removed.contains(&key) {
            self.removed.push(key);
        }
    }

    pub fn restore(&mut self, key: GoalKey) {
        self.removed.retain(|removed| *removed != key);
    }

    pub fn want(&mut self, key: GoalKey, wanted: bool) {
        let wish = if wanted { Wish::Run } else { Wish::Idle };
        self.set_wish(key, wish, |_| true);
    }

    pub fn want_target(&mut self, key: GoalKey, target: Option<EntityUuid>) {
        let wish = target.map_or(Wish::Idle, Wish::Hold);
        self.set_wish(key, wish, |spec| {
            spec.list == GoalList::Target && spec.flags.contains(ControlFlags::TARGET)
        });
    }

    fn set_wish(&mut self, key: GoalKey, wish: Wish, takes: impl FnOnce(GoalSpec) -> bool) {
        if let Some(at) = self.system_goal(key)
            && let Some(GoalEntry {
                goal,
                body: GoalBody::System { wish: held, .. },
            }) = self.entries.get_mut(at)
            && takes(goal.spec)
        {
            *held = wish;
        }
    }

    pub fn begin_evaluation(&mut self, stored: Option<EntityUuid>) {
        let Some(taken) = self.taken.filter(|&taken| stored != Some(taken)) else {
            return;
        };
        self.taken = None;
        for entry in &mut self.entries {
            if let GoalBody::System { wish, .. } = &mut entry.body
                && *wish == Wish::Hold(taken)
            {
                *wish = Wish::Idle;
            }
        }
    }

    fn change_target(&mut self) -> TargetChange {
        let wanted = self
            .entries
            .iter()
            .enumerate()
            .find_map(|(at, entry)| match entry.body {
                GoalBody::System {
                    wish: Wish::Hold(target),
                    ..
                } if self.selector.is_running(at) => Some(target),
                _ => None,
            });
        let taken = mem::replace(&mut self.taken, wanted);
        if taken == wanted {
            TargetChange::default()
        } else {
            TargetChange {
                release: taken,
                take: wanted,
            }
        }
    }

    pub fn go(
        &mut self,
        key: GoalKey,
        navigation: &mut Navigation,
        order: PathOrder,
    ) -> Option<OrderId> {
        let at = self.system_goal(key)?;
        if !self.selector.is_running(at) {
            return None;
        }
        let GoalBody::System { order: held, .. } = &mut self.entries.get_mut(at)?.body else {
            return None;
        };
        let id = navigation.go(order);
        *held = Some(id);
        Some(id)
    }

    #[must_use]
    pub fn is_running(&self, key: GoalKey) -> bool {
        self.entries
            .iter()
            .enumerate()
            .any(|(at, entry)| entry.goal.key == key && self.selector.is_running(at))
    }

    #[must_use]
    pub fn mind_progress(&self, navigation: &Navigation) -> Progress {
        self.mind_order
            .map_or(Progress::Idle, |id| navigation.progress(id))
    }

    fn system_flags(&self) -> ControlFlags {
        self.entries
            .iter()
            .enumerate()
            .filter(|(at, entry)| !entry.is_of_mind() && self.selector.is_running(*at))
            .fold(ControlFlags::NONE, |flags, (_, entry)| {
                flags.union(entry.goal.spec.flags)
            })
    }

    pub fn evaluate<G: Goals>(&mut self, mind: &mut G, disabled: ControlFlags) {
        let mut goals = ListedGoals {
            entries: &self.entries,
            removed: &self.removed,
            mind,
        };
        self.selector.evaluate(&self.entries, &mut goals, disabled);
        self.selection = Selection::Done;
    }

    #[must_use]
    pub fn has_work_between_evaluations(&self) -> bool {
        self.entries.iter().enumerate().any(|(at, entry)| {
            entry.is_of_mind()
                && entry.goal.spec.ticks == GoalTicks::EveryTick
                && self.selector.is_running(at)
        })
    }

    pub fn tick_between_evaluations<G: Goals>(&mut self, mind: &mut G) {
        let mut goals = ListedGoals {
            entries: &self.entries,
            removed: &self.removed,
            mind,
        };
        self.selector
            .tick_between_evaluations(&self.entries, &mut goals);
    }

    pub fn finish_evaluation(
        &mut self,
        navigation: &mut Navigation,
        disabled: ControlFlags,
        intents: &mut Intents,
    ) -> TargetChange {
        if self.selection == Selection::Due {
            self.evaluate(&mut NoGoals, disabled);
        }
        self.selection = Selection::Due;
        self.end_system_orders(navigation, Selector::is_running);
        self.apply_intents(navigation, intents);
        self.change_target()
    }

    pub fn apply_intents(&mut self, navigation: &mut Navigation, intents: &mut Intents) {
        let held = self.system_flags();
        let path = intents.path.take();
        match if held.contains(ControlFlags::MOVE) {
            Some(PathIntent::Stop)
        } else {
            path
        } {
            Some(PathIntent::Go(order)) => self.mind_order = Some(navigation.go(order)),
            Some(PathIntent::Stop) => self.end_mind_order(navigation),
            None => {}
        }
        if held.contains(ControlFlags::LOOK) && intents.look != Some(LookIntent::EndAround) {
            intents.look = None;
        }
        intents.jump &= !held.contains(ControlFlags::JUMP);
    }

    pub fn forget_orders(&mut self) {
        self.mind_order = None;
        for entry in &mut self.entries {
            if let GoalBody::System { order, .. } = &mut entry.body {
                *order = None;
            }
        }
    }

    pub fn end_orders(&mut self, navigation: Option<&mut Navigation>) -> Option<EntityUuid> {
        if let Some(navigation) = navigation {
            self.end_mind_order(navigation);
            self.end_system_orders(navigation, |_, _| false);
        }
        self.taken.take()
    }

    fn end_mind_order(&self, navigation: &mut Navigation) {
        if let Some(id) = self.mind_order {
            navigation.end(id);
        }
    }

    fn end_system_orders(
        &mut self,
        navigation: &mut Navigation,
        keeps: impl Fn(&Selector, usize) -> bool,
    ) {
        for (at, entry) in self.entries.iter_mut().enumerate() {
            if let GoalBody::System { order, .. } = &mut entry.body
                && !keeps(&self.selector, at)
                && let Some(id) = order.take()
            {
                navigation.end(id);
            }
        }
    }

    fn system_goal(&self, key: GoalKey) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.is_of_system(key))
    }

    fn insert(&mut self, first: usize, entry: GoalEntry) -> Result<usize, GoalRefusal> {
        if self.entries.len() >= Selector::CAPACITY {
            return Err(GoalRefusal::ListFull);
        }
        let rank = entry.rank();
        let at = self
            .entries
            .iter()
            .enumerate()
            .skip(first)
            .find(|(_, other)| other.rank() > rank)
            .map_or(self.entries.len(), |(at, _)| at);
        let mut last = entry;
        for later in self.entries.iter_mut().skip(at) {
            mem::swap(later, &mut last);
        }
        self.entries.push(last);
        self.selector.insert(at);
        Ok(at)
    }

    fn take(&mut self, at: usize) -> Option<GoalEntry> {
        let mut taken = self.entries.pop()?;
        for later in self.entries.iter_mut().skip(at).rev() {
            mem::swap(later, &mut taken);
        }
        self.selector.remove(at);
        Some(taken)
    }
}

struct ListedGoals<'a, G> {
    entries: &'a [GoalEntry],
    removed: &'a [GoalKey],
    mind: &'a mut G,
}

impl<G: Goals> ListedGoals<'_, G> {
    fn holds(&mut self, goal: usize, of_mind: impl Fn(&mut G, usize) -> bool) -> bool {
        match self.entries.get(goal) {
            Some(GoalEntry {
                body: GoalBody::System { wish, .. },
                ..
            }) => *wish != Wish::Idle,
            Some(GoalEntry {
                goal,
                body: GoalBody::Mind(index),
            }) => !self.removed.contains(&goal.key) && of_mind(self.mind, *index),
            None => false,
        }
    }

    fn act(&mut self, goal: usize, of_mind: impl Fn(&mut G, usize)) {
        if let Some(GoalEntry {
            body: GoalBody::Mind(index),
            ..
        }) = self.entries.get(goal)
        {
            of_mind(self.mind, *index);
        }
    }
}

impl<G: Goals> Goals for ListedGoals<'_, G> {
    fn can_start(&mut self, goal: usize) -> bool {
        self.holds(goal, G::can_start)
    }

    fn can_continue(&mut self, goal: usize) -> bool {
        self.holds(goal, G::can_continue)
    }

    fn start(&mut self, goal: usize) {
        self.act(goal, G::start);
    }

    fn stop(&mut self, goal: usize) {
        self.act(goal, G::stop);
    }

    fn tick(&mut self, goal: usize) {
        self.act(goal, G::tick);
    }
}

struct NoGoals;

impl Goals for NoGoals {
    fn can_start(&mut self, _: usize) -> bool {
        false
    }

    fn can_continue(&mut self, _: usize) -> bool {
        false
    }

    fn start(&mut self, _: usize) {}

    fn stop(&mut self, _: usize) {}

    fn tick(&mut self, _: usize) {}
}
