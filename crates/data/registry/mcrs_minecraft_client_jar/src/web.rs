use std::collections::{BTreeMap, HashSet};
use std::future::{Future, poll_fn};
use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::Poll;

use js_sys::{Array, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, future_to_promise};
use web_sys::{
    Cache, CacheStorage, Headers, ReadableStreamDefaultReader, Request, RequestCache, RequestInit,
    Response,
};

use crate::asset_object::BEDROCK;
use crate::pinned_layer::FONTS;
use crate::schedule::{Chunk, Plan, Ranges, Stepped, WORKERS};
use crate::{AssetObject, PinnedGroup, PinnedLayer, RELEASE};

const CACHE: &str = "mcrs-client-jar";
const STALL_MS: i32 = 30_000;
const MIN_BACKOFF_MS: i32 = 1_000;
const MAX_BACKOFF_MS: i32 = 30_000;
const OBJECT_ATTEMPTS: u32 = 4;

pub struct Download<P> {
    pick: P,
    plan: Plan,
    pieces: BTreeMap<u64, Vec<u8>>,
    served: HashSet<String>,
    backoff_ms: i32,
    due: bool,
    failure: Option<String>,
}

impl<P: FnMut(&str) -> bool> Download<P> {
    pub fn new(pick: P) -> Self {
        Self {
            pick,
            plan: Plan::new(&RELEASE, Ranges::default()),
            pieces: BTreeMap::new(),
            served: HashSet::new(),
            backoff_ms: MIN_BACKOFF_MS,
            due: false,
            failure: None,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.plan.is_delivered()
    }

    pub async fn step(&mut self) -> Stepped {
        if self.due {
            sleep(self.backoff_ms).await;
            self.backoff_ms = (self.backoff_ms * 2).min(MAX_BACKOFF_MS);
            self.due = false;
        }
        let chunks = self.plan.claim(WORKERS);
        if !chunks.is_empty() {
            self.round(&chunks).await;
        }
        let mut stepped = Stepped::default();
        let pieces = &self.pieces;
        self.plan
            .advance(|span| read(pieces, span), &mut self.pick, &mut stepped);
        let Stepped {
            done,
            total,
            total_known,
            status,
            ..
        } = self.plan.progress();
        (
            stepped.done,
            stepped.total,
            stepped.total_known,
            stepped.status,
        ) = (done, total, total_known, status);
        if let Some(failure) = &self.failure {
            stepped.status.clone_from(failure);
        }
        stepped
    }

    async fn round(&mut self, chunks: &[Chunk]) {
        let cache = open_cache().await;
        let keys: Vec<(String, bool)> = chunks
            .iter()
            .map(|chunk| {
                let key = format!(
                    "{}?bytes={}-{}",
                    RELEASE.jar.url, chunk.range.start, chunk.range.end
                );
                let first = self.served.insert(key.clone());
                (key, first)
            })
            .collect();
        let fetched = join_all(chunks.iter().zip(&keys).enumerate().map(
            |(id, (chunk, (key, first)))| {
                tracing::debug!(
                    worker = id,
                    group = chunk.group,
                    start = chunk.range.start,
                    end = chunk.range.end,
                    "fetching"
                );
                fetch_chunk(cache.as_ref(), key, *first, chunk.range.clone())
            },
        ))
        .await;
        let mut failure = None;
        for ((chunk, (key, _)), fetched) in chunks.iter().zip(&keys).zip(fetched) {
            let reached = chunk.range.start + fetched.bytes.len() as u64;
            if !fetched.bytes.is_empty() {
                self.keep(chunk.range.start, fetched.bytes);
                self.backoff_ms = MIN_BACKOFF_MS;
            }
            self.plan.settle(chunk, reached);
            match fetched.failure {
                Some(error) => failure = Some(error),
                None if fetched.from_network => {
                    if let (Some(cache), Ok(mut bytes)) =
                        (&cache, read(&self.pieces, chunk.range.clone()))
                    {
                        store(cache, key, &mut bytes).await;
                    }
                }
                None => {}
            }
        }
        self.failure = failure.map(|error| {
            self.due = true;
            let status = format!("{error}; retrying in {} s", self.backoff_ms / 1000);
            tracing::warn!("{status}");
            status
        });
    }

    fn keep(&mut self, at: u64, bytes: Vec<u8>) {
        trim(&mut self.pieces, &(at..at + bytes.len() as u64));
        self.pieces.insert(at, bytes);
    }
}

struct Fetched {
    bytes: Vec<u8>,
    failure: Option<String>,
    from_network: bool,
}

async fn fetch_chunk(cache: Option<&Cache>, key: &str, first: bool, range: Range<u64>) -> Fetched {
    if first
        && let Some(cache) = cache
        && let Some(bytes) = cached(cache, key).await
        && bytes.len() as u64 == range.end - range.start
    {
        return Fetched {
            bytes,
            failure: None,
            from_network: false,
        };
    }
    let mut bytes = Vec::new();
    let failure = stream(&range, &mut bytes).await.err();
    Fetched {
        bytes,
        failure,
        from_network: true,
    }
}

async fn stream(range: &Range<u64>, bytes: &mut Vec<u8>) -> Result<(), String> {
    let headers = Headers::new().map_err(describe)?;
    headers
        .set("Range", &format!("bytes={}-{}", range.start, range.end - 1))
        .map_err(describe)?;
    let init = RequestInit::new();
    init.set_method("GET");
    init.set_headers(&headers);
    init.set_cache(RequestCache::NoStore);
    let request = Request::new_with_str_and_init(RELEASE.jar.url, &init).map_err(describe)?;
    let window = web_sys::window().ok_or("no window")?;
    let response: Response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(describe)?
        .unchecked_into();
    let mut position = match response.status() {
        206 => range.start,
        200 => 0,
        status => return Err(format!("HTTP {status}")),
    };
    let reader: ReadableStreamDefaultReader = response
        .body()
        .ok_or("a response without a body")?
        .get_reader()
        .unchecked_into();
    let length = range.end - range.start;
    while (bytes.len() as u64) < length {
        let Some(data) = read_chunk(&reader).await? else {
            return Err(format!("the connection closed at byte {position}"));
        };
        let from = position.max(range.start + bytes.len() as u64);
        let to = (position + data.len() as u64).min(range.end);
        if from < to
            && let Some(part) = data.get((from - position) as usize..(to - position) as usize)
        {
            bytes.extend_from_slice(part);
        }
        position += data.len() as u64;
    }
    let _ = reader.cancel();
    Ok(())
}

async fn read_chunk(reader: &ReadableStreamDefaultReader) -> Result<Option<Vec<u8>>, String> {
    let read = JsFuture::from(Promise::race(&Array::of2(
        &reader.read(),
        &timeout(STALL_MS),
    )))
    .await
    .map_err(describe)?;
    if read.is_undefined() {
        let _ = reader.cancel();
        return Err("the download stalled".to_owned());
    }
    if Reflect::get(&read, &"done".into())
        .map_err(describe)?
        .as_bool()
        == Some(true)
    {
        return Ok(None);
    }
    let value = Reflect::get(&read, &"value".into()).map_err(describe)?;
    Ok(Some(Uint8Array::new(&value).to_vec()))
}

async fn join_all<F: Future>(futures: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let mut pending: Vec<Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
    let mut outputs: Vec<Option<F::Output>> = pending.iter().map(|_| None).collect();
    poll_fn(|context| {
        for (future, output) in pending.iter_mut().zip(&mut outputs) {
            if output.is_none()
                && let Poll::Ready(ready) = future.as_mut().poll(context)
            {
                *output = Some(ready);
            }
        }
        if outputs.iter().all(Option::is_some) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    outputs.into_iter().flatten().collect()
}

fn read(pieces: &BTreeMap<u64, Vec<u8>>, span: Range<u64>) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0; (span.end - span.start) as usize];
    let mut filled = 0;
    for (&start, piece) in pieces.range(..span.end) {
        let end = start + piece.len() as u64;
        if end <= span.start {
            continue;
        }
        let (from, to) = (start.max(span.start), end.min(span.end));
        let target = bytes.get_mut((from - span.start) as usize..(to - span.start) as usize);
        let source = piece.get((from - start) as usize..(to - start) as usize);
        if let (Some(target), Some(source)) = (target, source) {
            target.copy_from_slice(source);
            filled += to - from;
        }
    }
    if filled == span.end - span.start {
        Ok(bytes)
    } else {
        Err(format!("bytes {span:?} are not all held"))
    }
}

fn trim(pieces: &mut BTreeMap<u64, Vec<u8>>, cut: &Range<u64>) {
    let overlapping: Vec<u64> = pieces
        .range(..cut.end)
        .filter(|(start, piece)| **start + piece.len() as u64 > cut.start)
        .map(|(start, _)| *start)
        .collect();
    for start in overlapping {
        let Some(piece) = pieces.remove(&start) else {
            continue;
        };
        let end = start + piece.len() as u64;
        if start < cut.start
            && let Some(head) = piece.get(..(cut.start - start) as usize)
        {
            pieces.insert(start, head.to_vec());
        }
        if end > cut.end
            && let Some(tail) = piece.get((cut.end - start) as usize..)
        {
            pieces.insert(cut.end, tail.to_vec());
        }
    }
}

async fn store(cache: &Cache, key: &str, bytes: &mut [u8]) {
    let stored = Response::new_with_opt_u8_array(Some(bytes))
        .map(|response| cache.put_with_str(key, &response));
    if let Ok(put) = stored
        && let Err(error) = JsFuture::from(put).await
    {
        tracing::warn!("cannot cache {key}: {}", describe(error));
    }
}

fn wanted(group: PinnedGroup) -> impl Iterator<Item = &'static AssetObject<'static>> {
    group
        .objects()
        .iter()
        .filter(|object| object.path.starts_with(FONTS) || object.path.starts_with(BEDROCK))
}

pub fn web_objects_size() -> u64 {
    PinnedGroup::ALL
        .into_iter()
        .flat_map(wanted)
        .map(|object| object.size)
        .sum()
}

pub async fn pinned_assets(
    group: PinnedGroup,
    objects: &str,
    received: &Arc<AtomicU64>,
) -> PinnedLayer {
    let promises = Array::new();
    for object in wanted(group) {
        let url = object.url(objects);
        let received = Arc::clone(received);
        promises.push(&future_to_promise(async move {
            fetch_object(object, &url, &received)
                .await
                .map(|bytes| Uint8Array::from(bytes.as_slice()).into())
                .map_err(JsValue::from)
        }));
    }
    let settled = JsFuture::from(Promise::all_settled(&promises))
        .await
        .map(|settled| Array::from(&settled))
        .map_err(describe);
    PinnedLayer::gather(wanted(group).enumerate().map(|(index, object)| {
        let body = match &settled {
            Ok(settled) => settled_body(&settled.get(index as u32)),
            Err(error) => Err(error.clone()),
        };
        (object, body)
    }))
}

fn settled_body(outcome: &JsValue) -> Result<Vec<u8>, String> {
    let field = |name: &str| Reflect::get(outcome, &name.into()).map_err(describe);
    if field("status")?.as_string().as_deref() == Some("fulfilled") {
        Ok(Uint8Array::new(&field("value")?).to_vec())
    } else {
        Err(describe(field("reason")?))
    }
}

enum Miss {
    Refused(String),
    Failed(String),
}

async fn fetch_object(
    object: &AssetObject<'_>,
    url: &str,
    received: &AtomicU64,
) -> Result<Vec<u8>, String> {
    let mut backoff = MIN_BACKOFF_MS;
    let mut failure = String::new();
    for attempt in 0..OBJECT_ATTEMPTS {
        if attempt > 0 {
            sleep(backoff).await;
            backoff = (backoff * 2).min(MAX_BACKOFF_MS);
        }
        let mut counted = 0;
        let body = object_body(url, received, &mut counted)
            .await
            .and_then(|bytes| {
                if object.holds(&bytes) {
                    Ok(bytes)
                } else {
                    Err(Miss::Failed("it is not the pinned object".to_owned()))
                }
            });
        match body {
            Ok(bytes) => return Ok(bytes),
            Err(miss) => {
                received.fetch_sub(counted, Ordering::Relaxed);
                match miss {
                    Miss::Refused(error) => return Err(format!("{url}: {error}")),
                    Miss::Failed(error) => failure = error,
                }
            }
        }
    }
    Err(format!("{url}: {failure}"))
}

async fn object_body(url: &str, received: &AtomicU64, counted: &mut u64) -> Result<Vec<u8>, Miss> {
    let window = web_sys::window().ok_or_else(|| Miss::Refused("no window".to_owned()))?;
    let fetched = Promise::race(&Array::of2(&window.fetch_with_str(url), &timeout(STALL_MS)));
    let response = JsFuture::from(fetched)
        .await
        .map_err(|error| Miss::Refused(describe(error)))?;
    if response.is_undefined() {
        return Err(Miss::Failed("the download stalled".to_owned()));
    }
    let response: Response = response.unchecked_into();
    if !response.ok() {
        return Err(Miss::Failed(format!("HTTP {}", response.status())));
    }
    let reader: ReadableStreamDefaultReader = response
        .body()
        .ok_or_else(|| Miss::Failed("a response without a body".to_owned()))?
        .get_reader()
        .unchecked_into();
    let mut bytes = Vec::new();
    while let Some(data) = read_chunk(&reader).await.map_err(Miss::Failed)? {
        received.fetch_add(data.len() as u64, Ordering::Relaxed);
        *counted += data.len() as u64;
        bytes.extend_from_slice(&data);
    }
    Ok(bytes)
}

async fn open_cache() -> Option<Cache> {
    let window = web_sys::window()?;
    let caches = Reflect::get(&window, &"caches".into())
        .ok()
        .filter(|caches| !caches.is_undefined())?
        .unchecked_into::<CacheStorage>();
    match JsFuture::from(caches.open(CACHE)).await {
        Ok(cache) => Some(cache.unchecked_into()),
        Err(error) => {
            tracing::warn!("no cache for the client jar: {}", describe(error));
            None
        }
    }
}

async fn cached(cache: &Cache, key: &str) -> Option<Vec<u8>> {
    let hit = JsFuture::from(cache.match_with_str(key)).await.ok()?;
    if hit.is_undefined() {
        return None;
    }
    let buffer = hit.unchecked_into::<Response>().array_buffer().ok()?;
    let buffer = JsFuture::from(buffer).await.ok()?;
    Some(Uint8Array::new(&buffer).to_vec())
}

fn timeout(ms: i32) -> Promise {
    Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    })
}

async fn sleep(ms: i32) {
    let _ = JsFuture::from(timeout(ms)).await;
}

fn describe(error: JsValue) -> String {
    error
        .as_string()
        .or_else(|| {
            error
                .dyn_ref::<js_sys::Error>()
                .map(|error| String::from(error.message()))
        })
        .unwrap_or_else(|| format!("{error:?}"))
}
