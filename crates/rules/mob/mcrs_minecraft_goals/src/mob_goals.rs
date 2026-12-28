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
use crate::Goals;
use crate::KeyedGoal;
use crate::Selector;
use crate::TakenTarget;
use crate::Wish;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct MobGoals {
    entries: Vec<GoalEntry>,
    removed: Vec<GoalKey>,
    selector: Selector,
    selection: Selection,
    mind_order: Option<OrderId>,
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
                taken: TakenTarget::default(),
                before: None,
                order: None,
            },
        };
        self.insert(0, entry).map(|_| ())
    }

    pub fn remove_system_goal(
        &mut self,
        key: GoalKey,
        navigation: Option<&mut Navigation>,
        release: impl FnMut(EntityUuid),
    ) {
        let Some(at) = self.system_goal(key) else {
            return;
        };
        if let Some(GoalEntry {
            body:
                GoalBody::System {
                    mut taken,
                    before,
                    order,
                    ..
                },
            ..
        }) = self.take(at)
        {
            before.into_iter().chain(taken.stop()).for_each(release);
            if let Some(id) = order
                && let Some(navigation) = navigation
            {
                navigation.end(id);
            }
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

    pub fn drop_lost_wishes(
        &mut self,
        stored: Option<EntityUuid>,
        mut release: impl FnMut(EntityUuid),
    ) {
        for entry in &mut self.entries {
            if let GoalBody::System {
                wish,
                taken,
                before,
                ..
            } = &mut entry.body
            {
                let previous = before.take();
                if taken.get().is_some() && !taken.holds(stored) {
                    *wish = Wish::Idle;
                    taken.stop();
                    previous.into_iter().for_each(&mut release);
                }
            }
        }
    }

    pub fn release_targets(&mut self, release: impl FnMut(EntityUuid)) {
        self.release_where(Selector::is_running, release);
    }

    pub fn end_targets(&mut self, release: impl FnMut(EntityUuid)) {
        self.release_where(|_, _| false, release);
    }

    fn release_where(
        &mut self,
        keeps: impl Fn(&Selector, usize) -> bool,
        mut release: impl FnMut(EntityUuid),
    ) {
        for (at, entry) in self.entries.iter_mut().enumerate() {
            if let GoalBody::System {
                wish,
                taken,
                before,
                ..
            } = &mut entry.body
                && !(matches!(wish, Wish::Hold(_)) && keeps(&self.selector, at))
            {
                before
                    .take()
                    .into_iter()
                    .chain(taken.stop())
                    .for_each(&mut release);
            }
        }
    }

    pub fn take_targets(&mut self, mut take: impl FnMut(EntityUuid)) {
        for (at, entry) in self.entries.iter_mut().enumerate() {
            if let GoalBody::System {
                wish: Wish::Hold(target),
                taken,
                before,
                ..
            } = &mut entry.body
                && self.selector.is_running(at)
                && taken.get() != Some(*target)
            {
                *before = taken.get();
                taken.start(*target);
                take(*target);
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

    pub fn finish_evaluation(
        &mut self,
        navigation: &mut Navigation,
        disabled: ControlFlags,
        intents: &mut Intents,
    ) {
        if self.selection == Selection::Due {
            self.evaluate(&mut NoGoals, disabled);
        }
        self.selection = Selection::Due;
        self.end_system_orders(navigation, Selector::is_running);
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
    }

    pub fn forget_orders(&mut self) {
        self.mind_order = None;
        for entry in &mut self.entries {
            if let GoalBody::System { order, .. } = &mut entry.body {
                *order = None;
            }
        }
    }

    pub fn end_orders(&mut self, navigation: &mut Navigation) {
        self.end_mind_order(navigation);
        self.end_system_orders(navigation, |_, _| false);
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
