use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::ComponentId;
use bevy_ecs::prelude::{FromWorld, Local, Res, ResMut, World};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Deferred, SystemBuffer, SystemMeta, SystemParam};
use bevy_ecs::world::DeferredWorld;
use bevy_tasks::futures::check_ready;
use bevy_tasks::futures_lite::FutureExt;
use bevy_tasks::{IoTaskPool, Task, TaskPool};
use mcrs_minecraft_engine_bus::WallClock;
use mcrs_minecraft_engine_session::PlayerSession;
use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;
use std::marker::PhantomData;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

pub const SUGGESTION_WAIT: Duration = Duration::from_secs(2);
const LONGEST_LOAD: Duration = Duration::from_secs(30);

#[diagnostic::on_unimplemented(
    message = "`{Self}` is not data that a command can load",
    label = "not a `Load`",
    note = "implement `Load` for the type of the loaded value: its key, its store and the function that starts the load"
)]
pub trait Load: Sized + Send + Sync + 'static {
    type Key: Clone + Eq + Hash + Send + Sync + 'static;
    type Store: Resource;

    fn keep(store: &Self::Store) -> Duration;
    fn load(store: &Self::Store, key: Self::Key) -> Loading<Self>;
}

pub struct Loading<L>(Task<Result<L, String>>);

impl<L: Send + 'static> Loading<L> {
    pub fn new<E: fmt::Display>(
        future: impl Future<Output = Result<L, E>> + Send + 'static,
    ) -> Self {
        let guarded = async move {
            match AssertUnwindSafe(future).catch_unwind().await {
                Ok(result) => result.map_err(|error| error.to_string()),
                Err(_) => Err("the load panicked".to_owned()),
            }
        };
        Self(IoTaskPool::get_or_init(TaskPool::default).spawn(guarded))
    }
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct NotLoaded(());

#[derive(Clone, Copy, Debug)]
pub struct LoadWait {
    table: ComponentId,
    awaited: Awaited,
    ended: fn(&mut World, u64) -> bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Awaited {
    load: u64,
    until: Duration,
}

impl Awaited {
    fn end_of(load: u64) -> Self {
        Self {
            load,
            until: Duration::MAX,
        }
    }
}

impl PartialEq for LoadWait {
    fn eq(&self, other: &Self) -> bool {
        self.table == other.table && self.awaited == other.awaited
    }
}

impl LoadWait {
    #[must_use]
    pub fn is_over(self, world: &mut World) -> bool {
        let now = world.get_resource::<WallClock>().map(real_time);
        now.is_none_or(|now| now >= self.awaited.until) || (self.ended)(world, self.awaited.load)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadCaller {
    #[default]
    Other,
    Request {
        player: PlayerSession,
        number: u64,
    },
    Line {
        number: u64,
    },
}

#[derive(Resource, Debug, Default)]
pub struct CurrentLoads {
    last_caller: u64,
    caller: LoadCaller,
    missed: Option<LoadWait>,
}

impl CurrentLoads {
    pub fn number_caller(world: &mut World) -> u64 {
        let Some(current) = world.get_resource_mut::<Self>() else {
            return 0;
        };
        let number = current.last_caller.wrapping_add(1);
        current
            .map_unchanged(|current| &mut current.last_caller)
            .set_if_neq(number);
        number
    }

    pub fn begin(world: &mut World, caller: LoadCaller) {
        if let Some(mut current) = world.get_resource_mut::<Self>() {
            let last_caller = current.last_caller;
            *current = Self {
                last_caller,
                caller,
                missed: None,
            };
        }
    }

    pub fn end(world: &mut World) -> Option<LoadWait> {
        let missed = world.get_resource::<Self>()?.missed;
        Self::begin(world, LoadCaller::Other);
        missed
    }
}

#[derive(Default)]
struct Missed(Option<LoadWait>);

impl SystemBuffer for Missed {
    fn queue(&mut self, _: &SystemMeta, mut world: DeferredWorld<'_>) {
        if let Some(wait) = self.0.take()
            && let Some(current) = world.get_resource_mut::<CurrentLoads>()
        {
            current
                .map_unchanged(|current| &mut current.missed)
                .set_if_neq(Some(wait));
        }
    }
}

struct Started<L: Load> {
    caller: LoadCaller,
    keep: Duration,
    id: u64,
    key: L::Key,
    last_caller: u64,
    since: Duration,
    task: Loading<L>,
}

struct Kept<L> {
    last_caller: u64,
    value: Option<L>,
    until: Duration,
    drop_at: Duration,
}

impl<L> Kept<L> {
    fn serves(&self, caller: LoadCaller, now: Duration) -> bool {
        let is_current = self.until >= now;
        match caller {
            LoadCaller::Line { number } => {
                self.last_caller >= number || (self.value.is_none() && is_current)
            }
            LoadCaller::Request { .. } | LoadCaller::Other => is_current,
        }
    }
}

#[derive(Resource)]
struct LoadTable<L: Load> {
    kept: HashMap<L::Key, Kept<L>>,
    started: Vec<Started<L>>,
    next: u64,
}

impl<L: Load> Default for LoadTable<L> {
    fn default() -> Self {
        Self {
            kept: HashMap::new(),
            started: Vec::new(),
            next: 0,
        }
    }
}

impl<L: Load> LoadTable<L> {
    fn settle(&mut self, id: u64, now: Duration) -> bool {
        let Ok(index) = self.started.binary_search_by_key(&id, |load| load.id) else {
            return true;
        };
        let Some(started) = self.started.get_mut(index) else {
            return true;
        };
        let result = check_ready(&mut started.task.0).or_else(|| {
            let late = now.saturating_sub(started.since) >= LONGEST_LOAD;
            late.then(|| Err(format!("the load did not end in {LONGEST_LOAD:?}")))
        });
        let Some(result) = result else {
            return false;
        };
        let keep = match &result {
            Ok(_) => started.keep.max(SUGGESTION_WAIT),
            Err(error) => {
                let name = std::any::type_name::<L>();
                tracing::error!("{name} did not load: {error}");
                SUGGESTION_WAIT
            }
        };
        let kept = Kept {
            last_caller: started.last_caller,
            value: result.ok(),
            until: now.saturating_add(keep),
            drop_at: now.saturating_add(keep.max(LONGEST_LOAD)),
        };
        let key = started.key.clone();
        if self
            .kept
            .get(&key)
            .is_none_or(|old| old.last_caller <= kept.last_caller)
        {
            self.kept.insert(key, kept);
        }
        self.started.retain(|load| load.id != id);
        true
    }

    fn sweep(&mut self, now: Duration) {
        for index in (0..self.started.len()).rev() {
            if let Some(id) = self.started.get(index).map(|load| load.id) {
                self.settle(id, now);
            }
        }
        self.kept.retain(|_, kept| kept.drop_at >= now);
    }

    fn serves(&mut self, key: &L::Key, caller: LoadCaller, now: Duration) -> bool {
        let kept = self.kept.get_mut(key);
        let Some(kept) = kept.filter(|kept| kept.serves(caller, now)) else {
            return false;
        };
        if matches!(caller, LoadCaller::Line { .. }) {
            kept.drop_at = kept.drop_at.max(now.saturating_add(LONGEST_LOAD));
        }
        true
    }

    fn running(&self, key: &L::Key, caller: LoadCaller) -> Option<u64> {
        let joins = |load: &&Started<L>| {
            load.key == *key
                && match caller {
                    LoadCaller::Line { number } => load.last_caller >= number,
                    LoadCaller::Request { .. } | LoadCaller::Other => true,
                }
        };
        self.started.iter().rfind(joins).map(|load| load.id)
    }

    fn running_of_older_request(&self, caller: LoadCaller, now: Duration) -> Option<Awaited> {
        let LoadCaller::Request { player, number } = caller else {
            return None;
        };
        let blocks = |load: &&Started<L>| {
            let is_older = matches!(
                load.caller,
                LoadCaller::Request { player: owner, number: old } if owner == player && old != number
            );
            is_older && now.saturating_sub(load.since) < SUGGESTION_WAIT
        };
        let older = self.started.iter().find(blocks)?;
        Some(Awaited {
            load: older.id,
            until: older.since.saturating_add(SUGGESTION_WAIT),
        })
    }
}

fn real_time(clock: &WallClock) -> Duration {
    Duration::from_millis(clock.unix_millis)
}

fn ended<L: Load>(world: &mut World, id: u64) -> bool {
    let now = world.get_resource::<WallClock>().map(real_time);
    let table = world.get_resource_mut::<LoadTable<L>>();
    now.zip(table)
        .is_none_or(|(now, mut table)| table.settle(id, now))
}

struct Registered<L> {
    table: ComponentId,
    load: PhantomData<fn() -> L>,
}

impl<L: Load> FromWorld for Registered<L> {
    fn from_world(world: &mut World) -> Self {
        world.init_resource::<CurrentLoads>();
        Self {
            table: world.init_resource::<LoadTable<L>>(),
            load: PhantomData,
        }
    }
}

#[derive(SystemParam)]
pub struct Loads<'w, 's, L: Load> {
    table: ResMut<'w, LoadTable<L>>,
    current: Res<'w, CurrentLoads>,
    clock: Res<'w, WallClock>,
    missed: Deferred<'s, Missed>,
    store: Res<'w, <L as Load>::Store>,
    registered: Local<'s, Registered<L>>,
}

impl<L: Load> Loads<'_, '_, L> {
    pub fn get(&mut self, key: impl Into<L::Key>) -> Result<&L, NotLoaded> {
        let values = self.get_all([key])?;
        values.into_iter().next().ok_or(NotLoaded(()))
    }

    pub fn get_all(
        &mut self,
        keys: impl IntoIterator<Item = impl Into<L::Key>>,
    ) -> Result<Vec<&L>, NotLoaded> {
        let keys: Vec<L::Key> = keys.into_iter().map(Into::into).collect();
        let now = real_time(&self.clock);
        let mut first = None;
        for key in &keys {
            first = first.or(self.start(key, now));
        }
        if let Some(awaited) = first {
            self.missed.0 = Some(LoadWait {
                table: self.registered.table,
                awaited,
                ended: ended::<L>,
            });
            return Err(NotLoaded(()));
        }
        let kept = &self.table.kept;
        keys.iter()
            .map(|key| kept.get(key)?.value.as_ref())
            .collect::<Option<Vec<&L>>>()
            .ok_or(NotLoaded(()))
    }

    pub fn forget(mut self, keys: impl IntoIterator<Item = L::Key>) {
        for key in keys {
            self.table.kept.remove(&key);
            self.table.started.retain(|load| load.key != key);
        }
    }

    fn start(&mut self, key: &L::Key, now: Duration) -> Option<Awaited> {
        let CurrentLoads {
            caller,
            last_caller,
            ..
        } = *self.current;
        let table = &mut *self.table;
        if table.serves(key, caller, now) {
            return None;
        }
        if let Some(running) = table.running(key, caller) {
            if !table.settle(running, now) {
                return Some(Awaited::end_of(running));
            }
            if table.serves(key, caller, now) {
                return None;
            }
        }
        if let Some(older) = table.running_of_older_request(caller, now) {
            return Some(older);
        }
        table.sweep(now);
        let id = table.next;
        table.next = table.next.wrapping_add(1);
        table.started.push(Started {
            caller,
            keep: L::keep(&self.store),
            id,
            key: key.clone(),
            last_caller,
            since: now,
            task: L::load(&self.store, key.clone()),
        });
        Some(Awaited::end_of(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource)]
    struct Shelf;

    struct Book;

    impl Load for Book {
        type Key = u8;
        type Store = Shelf;

        fn keep(_: &Shelf) -> Duration {
            Duration::ZERO
        }

        fn load(_: &Shelf, _: u8) -> Loading<Self> {
            Loading::new(std::future::ready(Ok::<_, String>(Self)))
        }
    }

    #[test]
    fn a_value_stays_while_a_line_reads_it_and_goes_when_no_line_does() {
        let line = LoadCaller::Line { number: 1 };
        let second = Duration::from_secs(1);
        let mut table = LoadTable::<Book>::default();
        for key in [0, 1] {
            let kept = Kept {
                last_caller: 1,
                value: Some(Book),
                until: second * 2,
                drop_at: LONGEST_LOAD,
            };
            table.kept.insert(key, kept);
        }
        for run in 1..=4 {
            let now = second * 20 * run;
            assert!(table.serves(&0, line, now), "run {run}");
            table.sweep(now);
        }
        assert!(!table.serves(&1, line, second * 80));
    }
}
