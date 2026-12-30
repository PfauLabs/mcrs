use std::cell::RefCell;
use std::fmt::Debug;
use std::sync::{Arc, Mutex, PoisonError};

use rustc_hash::FxHashMap;
use tracing::Subscriber;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

use mcrs_minecraft_lobby_scenario::Clock;
use mcrs_minecraft_lobby_scenario::{LongSpan, SpanRecords, SpanTotal};

const BUCKET_US: u64 = 250_000;
const LONG_US: u64 = 2_000;

type SpanName = Arc<str>;

#[derive(Clone)]
struct Named(SpanName);

#[derive(Default)]
struct Total {
    count: u64,
    total_us: u64,
    self_us: u64,
    max_us: u64,
}

#[derive(Default)]
struct ThreadSpans {
    totals: FxHashMap<(u64, SpanName), Total>,
    long: Vec<LongSpan>,
}

struct Open {
    id: Id,
    name: SpanName,
    started_us: u64,
    children_us: u64,
}

struct ThreadState {
    thread: String,
    open: Vec<Open>,
    finished: Arc<Mutex<ThreadSpans>>,
}

thread_local! {
    static STATE: RefCell<Option<ThreadState>> = const { RefCell::new(None) };
}

#[derive(Clone)]
pub(crate) struct SpanTimes {
    clock: Clock,
    threads: Arc<Mutex<Vec<Arc<Mutex<ThreadSpans>>>>>,
}

impl SpanTimes {
    pub fn new(clock: Clock) -> Self {
        Self {
            clock,
            threads: Arc::default(),
        }
    }

    pub fn take(&self) -> SpanRecords {
        let mut records = SpanRecords::default();
        let threads = self.threads.lock().unwrap_or_else(PoisonError::into_inner);
        let mut merged: FxHashMap<(u64, SpanName), Total> = FxHashMap::default();
        for thread in threads.iter() {
            let taken = std::mem::take(&mut *thread.lock().unwrap_or_else(PoisonError::into_inner));
            records.long.extend(taken.long);
            for (key, total) in taken.totals {
                let sum = merged.entry(key).or_default();
                sum.count += total.count;
                sum.total_us += total.total_us;
                sum.self_us += total.self_us;
                sum.max_us = sum.max_us.max(total.max_us);
            }
        }
        records.totals = merged
            .into_iter()
            .map(|((bucket, name), total)| SpanTotal {
                at_us: bucket * BUCKET_US,
                name: name.to_string(),
                count: total.count,
                total_us: total.total_us,
                self_us: total.self_us,
                max_us: total.max_us,
            })
            .collect();
        records.totals.sort_unstable_by(|left, right| {
            (left.at_us, &left.name).cmp(&(right.at_us, &right.name))
        });
        records.long.sort_unstable_by_key(|span| span.at_us);
        records
    }

    fn with_state(&self, run: impl FnOnce(&mut ThreadState)) {
        STATE.with(|state| {
            let Ok(mut state) = state.try_borrow_mut() else {
                return;
            };
            run(state.get_or_insert_with(|| {
                let finished = Arc::default();
                self.threads
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(Arc::clone(&finished));
                ThreadState {
                    thread: std::thread::current()
                        .name()
                        .unwrap_or("unnamed")
                        .to_owned(),
                    open: Vec::new(),
                    finished,
                }
            }));
        });
    }
}

struct NameField(Option<String>);

impl Visit for NameField {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "name" {
            self.0 = Some(value.to_owned());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "name" {
            self.0 = Some(format!("{value:?}"));
        }
    }
}

fn name_of(attributes: &Attributes<'_>) -> SpanName {
    let mut field = NameField(None);
    attributes.record(&mut field);
    let kind = attributes.metadata().name();
    match field.0 {
        Some(name) => format!("{kind}: {}", name.trim_matches('"')).into(),
        None => kind.into(),
    }
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for SpanTimes {
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        if let Some(span) = context.span(id) {
            span.extensions_mut().insert(Named(name_of(attributes)));
        }
    }

    fn on_enter(&self, id: &Id, context: Context<'_, S>) {
        let Some(name) = context
            .span(id)
            .and_then(|span| span.extensions().get::<Named>().cloned())
        else {
            return;
        };
        self.with_state(|state| {
            state.open.push(Open {
                id: id.clone(),
                name: name.0,
                started_us: self.clock.now(),
                children_us: 0,
            });
        });
    }

    fn on_exit(&self, id: &Id, _: Context<'_, S>) {
        self.with_state(|state| {
            let Some(at) = state.open.iter().rposition(|open| open.id == *id) else {
                return;
            };
            let now = self.clock.now();
            let Some(open) = state.open.drain(at..).next() else {
                return;
            };
            let total_us = now.saturating_sub(open.started_us);
            let self_us = total_us.saturating_sub(open.children_us);
            if let Some(parent) = state.open.last_mut() {
                parent.children_us += total_us;
            }
            let mut finished = state
                .finished
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if total_us >= LONG_US {
                finished.long.push(LongSpan {
                    at_us: open.started_us,
                    name: open.name.to_string(),
                    thread: state.thread.clone(),
                    total_us,
                    self_us,
                });
            }
            let total = finished
                .totals
                .entry((open.started_us / BUCKET_US, open.name))
                .or_default();
            total.count += 1;
            total.total_us += total_us;
            total.self_us += self_us;
            total.max_us = total.max_us.max(total_us);
        });
    }
}
