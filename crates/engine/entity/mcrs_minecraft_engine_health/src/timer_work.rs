use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_entity::Player;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimerList {
    Players,
    Others,
}

impl TimerList {
    pub(crate) const fn of(player: Option<&Player>) -> Self {
        match player {
            Some(_) => Self::Players,
            None => Self::Others,
        }
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct TimerWork {
    others: WorkList,
    players: WorkList,
}

#[derive(Debug, Default)]
pub(crate) struct WorkList {
    entities: Vec<Entity>,
    sorted: usize,
}

impl TimerWork {
    pub(crate) fn add(&mut self, entity: Entity, list: TimerList) {
        match list {
            TimerList::Players => self.players.entities.push(entity),
            TimerList::Others => self.others.entities.push(entity),
        }
    }

    pub(crate) fn has_others(&self) -> bool {
        !self.others.entities.is_empty()
    }

    pub(crate) fn has_players(&self) -> bool {
        !self.players.entities.is_empty()
    }

    pub(crate) fn others(&mut self) -> &mut WorkList {
        self.others.deduplicate();
        &mut self.others
    }

    pub(crate) fn players(&mut self) -> &mut WorkList {
        self.players.deduplicate();
        &mut self.players
    }
}

impl WorkList {
    pub(crate) fn iter(&self) -> impl Iterator<Item = Entity> {
        self.entities.iter().copied()
    }

    fn deduplicate(&mut self) {
        if self.entities.len() == self.sorted {
            return;
        }
        self.entities.sort_unstable();
        self.entities.dedup();
        self.sorted = self.entities.len();
    }

    pub(crate) fn retain(&mut self, keep: impl FnMut(&Entity) -> bool) {
        self.entities.retain(keep);
        self.sorted = self.entities.len();
    }
}
