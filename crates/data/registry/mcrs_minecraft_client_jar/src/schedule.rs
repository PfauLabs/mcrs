use std::collections::BTreeSet;
use std::ops::Range;

use crate::assets::DirectoryExt;
use crate::fonts::{FontHint, font_textures, is_font_definition, is_texture};
use crate::{Artifact, Release, is_web_resource, verify};
use mcrs_zip::{Directory, Files};

pub(crate) const HINTED_FONTS: u32 = 0;
pub(crate) const DIRECTORY: u32 = 1;
pub(crate) const FONTS: u32 = 2;
pub(crate) const TEXTURES: u32 = 3;
pub(crate) const ASSETS: u32 = 4;
#[cfg(not(target_family = "wasm"))]
pub(crate) const REST: u32 = 5;

pub(crate) const WORKERS: usize = 4;

const CHUNK: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ranges(Vec<Range<u64>>);

impl Ranges {
    #[cfg(not(target_family = "wasm"))]
    fn record(&self) -> String {
        self.0
            .iter()
            .map(|range| format!("{} {}\n", range.start, range.end))
            .collect()
    }

    pub(crate) fn insert(&mut self, range: Range<u64>) {
        if range.is_empty() {
            return;
        }
        let mut joined = range;
        self.0.retain(|held| {
            let apart = held.end < joined.start || held.start > joined.end;
            if !apart {
                joined = joined.start.min(held.start)..joined.end.max(held.end);
            }
            apart
        });
        self.0.push(joined);
        self.0.sort_by_key(|held| held.start);
    }

    pub(crate) fn remove(&mut self, cut: &Range<u64>) {
        self.0 = self
            .0
            .iter()
            .flat_map(|held| {
                [
                    held.start..held.end.min(cut.start),
                    held.start.max(cut.end)..held.end,
                ]
            })
            .filter(|piece| !piece.is_empty())
            .collect();
    }

    pub(crate) fn gaps(&self, within: &Range<u64>) -> Vec<Range<u64>> {
        let mut gaps = Vec::new();
        let mut at = within.start;
        for held in &self.0 {
            if held.end <= at {
                continue;
            }
            if held.start >= within.end {
                break;
            }
            if held.start > at {
                gaps.push(at..held.start);
            }
            at = held.end;
        }
        if at < within.end {
            gaps.push(at..within.end);
        }
        gaps
    }

    pub(crate) fn covers(&self, spans: &[Range<u64>]) -> bool {
        spans.iter().all(|span| self.gaps(span).is_empty())
    }

    pub(crate) fn len(&self) -> u64 {
        self.0.iter().map(|range| range.end - range.start).sum()
    }

    fn covered(&self, spans: &Ranges) -> u64 {
        spans
            .0
            .iter()
            .map(|span| {
                let missing: u64 = self.gaps(span).iter().map(|gap| gap.end - gap.start).sum();
                span.end - span.start - missing
            })
            .sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Chunk {
    pub(crate) group: u32,
    pub(crate) range: Range<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Accounting {
    Counted,
    Uncounted,
}

#[derive(Debug, Default)]
pub(crate) struct Queue {
    pending: BTreeSet<(u32, u64, u64)>,
    claimed: Ranges,
    held: Ranges,
    counted: Ranges,
}

impl Queue {
    pub(crate) fn resume(held: Ranges) -> Self {
        Self {
            claimed: held.clone(),
            held,
            ..Self::default()
        }
    }

    pub(crate) fn enqueue(&mut self, group: u32, spans: &[Range<u64>], accounting: Accounting) {
        for span in spans {
            if accounting == Accounting::Counted {
                self.counted.insert(span.clone());
            }
            for gap in self.claimed.gaps(span) {
                self.claimed.insert(gap.clone());
                let mut at = gap.start;
                while at < gap.end {
                    let end = (at + CHUNK).min(gap.end);
                    self.pending.insert((group, at, end));
                    at = end;
                }
            }
        }
    }

    pub(crate) fn next(&mut self) -> Option<Chunk> {
        self.pending.pop_first().map(|(group, start, end)| Chunk {
            group,
            range: start..end,
        })
    }

    pub(crate) fn wrote(&mut self, range: Range<u64>) {
        self.held.insert(range);
    }

    pub(crate) fn release(&mut self, chunk: &Chunk, reached: u64) {
        if reached < chunk.range.end {
            self.pending
                .insert((chunk.group, reached.max(chunk.range.start), chunk.range.end));
        }
    }

    pub(crate) fn forget(&mut self, spans: &[Range<u64>]) {
        for span in spans {
            self.held.remove(span);
            self.claimed.remove(span);
        }
    }

    pub(crate) fn withdraw(&mut self, spans: &[Range<u64>]) {
        self.forget(spans);
        let (dropped, kept): (BTreeSet<_>, BTreeSet<_>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|&(_, start, end)| {
                spans
                    .iter()
                    .any(|span| start < span.end && span.start < end)
            });
        self.pending = kept;
        for (_, start, end) in dropped {
            self.claimed.remove(&(start..end));
        }
        for span in spans {
            self.counted.remove(span);
        }
    }

    pub(crate) fn holds(&self, spans: &[Range<u64>]) -> bool {
        self.held.covers(spans)
    }

    fn progress(&self, status: String) -> Stepped {
        Stepped {
            done: self.held.covered(&self.counted),
            total: self.counted.len(),
            total_known: false,
            status,
            fonts: None,
            assets: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stepped {
    pub done: u64,
    pub total: u64,
    pub total_known: bool,
    pub status: String,
    pub fonts: Option<Files>,
    pub assets: Option<Files>,
}

enum Phase {
    HintedFonts {
        hint: FontHint,
        spans: Vec<Range<u64>>,
    },
    Directory {
        hinted: Option<(FontHint, Vec<Range<u64>>)>,
    },
    FontDefinitions {
        directory: Directory,
        spans: Vec<Range<u64>>,
    },
    FontTextures {
        directory: Directory,
        files: Files,
        names: BTreeSet<String>,
        spans: Vec<Range<u64>>,
    },
    Assets {
        directory: Directory,
        textures: Vec<Range<u64>>,
        everything: Vec<Range<u64>>,
        hinted: bool,
    },
    Delivered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Whole,
    Web,
}

impl Reach {
    pub(crate) const THIS_BUILD: Self = if cfg!(target_family = "wasm") {
        Self::Web
    } else {
        Self::Whole
    };

    fn wants(self, name: &str) -> bool {
        self == Self::Whole || is_web_resource(name)
    }
}

pub(crate) struct Plan {
    queue: Queue,
    phase: Phase,
    tail: Range<u64>,
    directory_artifact: Artifact<'static>,
    host: &'static str,
    reach: Reach,
    fonts_delivered: bool,
}

impl Plan {
    pub(crate) fn new(release: &'static Release<'static>, held: Ranges) -> Self {
        Self::reaching(release, held, Reach::THIS_BUILD)
    }

    pub(crate) fn reaching(release: &'static Release<'static>, held: Ranges, reach: Reach) -> Self {
        let host = release.jar.url.split('/').nth(2).unwrap_or(release.jar.url);
        let tail = release.jar.size - release.directory.size..release.jar.size;
        let mut queue = Queue::resume(held);
        let mut needs_directory = true;
        let phase = match FontHint::for_release(release) {
            Some(hint) => {
                let spans = hint.spans();
                queue.enqueue(HINTED_FONTS, &spans, Accounting::Counted);
                if reach == Reach::Web && !hint.assets.is_empty() {
                    queue.enqueue(TEXTURES, &hint.assets.textures(), Accounting::Counted);
                    queue.enqueue(ASSETS, &hint.assets.spans(), Accounting::Counted);
                    needs_directory = false;
                }
                Phase::HintedFonts { hint, spans }
            }
            None => Phase::Directory { hinted: None },
        };
        if needs_directory {
            queue.enqueue(DIRECTORY, std::slice::from_ref(&tail), Accounting::Counted);
        }
        Self {
            queue,
            phase,
            tail,
            directory_artifact: release.directory,
            host,
            reach,
            fonts_delivered: false,
        }
    }

    pub(crate) fn claim(&mut self, count: usize) -> Vec<Chunk> {
        let mut chunks = Vec::with_capacity(count);
        while chunks.len() < count
            && let Some(chunk) = self.queue.next()
        {
            if !self.queue.holds(std::slice::from_ref(&chunk.range)) {
                chunks.push(chunk);
            }
        }
        chunks
    }

    pub(crate) fn settle(&mut self, chunk: &Chunk, reached: u64) {
        if reached > chunk.range.start {
            self.queue.wrote(chunk.range.start..reached);
        }
        self.queue.release(chunk, reached);
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn record(&self) -> String {
        self.queue.held.record()
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn holds(&self, spans: &[Range<u64>]) -> bool {
        self.queue.holds(spans)
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn fetch_again(&mut self, spans: &[Range<u64>]) {
        self.queue.forget(spans);
        self.queue.enqueue(REST, spans, Accounting::Uncounted);
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn fetch_rest(&mut self, spans: &[Range<u64>]) {
        self.queue.enqueue(REST, spans, Accounting::Uncounted);
    }

    pub(crate) fn is_delivered(&self) -> bool {
        matches!(self.phase, Phase::Delivered)
    }

    pub(crate) fn progress(&self) -> Stepped {
        let what = match &self.phase {
            Phase::HintedFonts { .. }
            | Phase::FontDefinitions { .. }
            | Phase::FontTextures { .. } => "fonts",
            Phase::Directory { .. } => "the jar index",
            Phase::Assets { textures, .. } if !self.queue.holds(textures) => "textures",
            Phase::Assets { .. } => "models",
            Phase::Delivered => "the rest of the jar",
        };
        Stepped {
            total_known: match &self.phase {
                Phase::Assets { .. } | Phase::Delivered => true,
                Phase::HintedFonts { hint, .. } => {
                    self.reach == Reach::Web && !hint.assets.is_empty()
                }
                _ => false,
            },
            ..self
                .queue
                .progress(format!("Downloading {what} from {}", self.host))
        }
    }

    fn waiting(&self) -> Option<&[Range<u64>]> {
        match &self.phase {
            Phase::HintedFonts { spans, .. }
            | Phase::FontDefinitions { spans, .. }
            | Phase::FontTextures { spans, .. } => Some(spans),
            Phase::Directory { .. } => Some(std::slice::from_ref(&self.tail)),
            Phase::Assets { everything, .. } => Some(everything),
            Phase::Delivered => None,
        }
    }

    pub(crate) fn advance(
        &mut self,
        read: impl Fn(Range<u64>) -> Result<Vec<u8>, String>,
        pick: &mut impl FnMut(&str) -> bool,
        stepped: &mut Stepped,
    ) {
        while self.waiting().is_some_and(|spans| self.queue.holds(spans)) {
            let phase = std::mem::replace(&mut self.phase, Phase::Delivered);
            self.phase = self.next(phase, &read, pick, stepped);
        }
    }

    fn next(
        &mut self,
        phase: Phase,
        read: &impl Fn(Range<u64>) -> Result<Vec<u8>, String>,
        pick: &mut impl FnMut(&str) -> bool,
        stepped: &mut Stepped,
    ) -> Phase {
        let reach = self.reach;
        match phase {
            Phase::HintedFonts { hint, spans } => self.hinted_fonts(hint, spans, read, stepped),
            Phase::Directory { hinted } => self.directory(read, hinted),
            Phase::FontDefinitions { directory, spans } => {
                match unpack(read, &directory, &spans, is_font_definition) {
                    Ok(files) => {
                        let names = font_textures(&files);
                        let spans = directory.spans(|name| names.contains(name));
                        self.queue.enqueue(FONTS, &spans, Accounting::Counted);
                        Phase::FontTextures {
                            directory,
                            files,
                            names,
                            spans,
                        }
                    }
                    Err(error) => {
                        tracing::warn!("{error}; fetching the font definitions again");
                        self.queue.forget(&spans);
                        self.font_definitions(directory)
                    }
                }
            }
            Phase::FontTextures {
                directory,
                mut files,
                names,
                spans,
            } => match unpack(read, &directory, &spans, |name| names.contains(name)) {
                Ok(more) => {
                    files.extend(more);
                    tracing::info!(files = files.len(), "fonts arrived");
                    if !self.fonts_delivered {
                        stepped.fonts = Some(files);
                    }
                    self.assets(directory)
                }
                Err(error) => {
                    tracing::warn!("{error}; fetching the font textures again");
                    self.queue.forget(&spans);
                    self.font_definitions(directory)
                }
            },
            Phase::Assets {
                directory,
                textures,
                everything,
                hinted,
            } => match unpack(read, &directory, &everything, |name| {
                reach.wants(name) && pick(name)
            }) {
                Ok(files) => {
                    tracing::info!(files = files.len(), "assets arrived");
                    stepped.assets = Some(files);
                    Phase::Delivered
                }
                Err(error) if hinted => {
                    tracing::warn!(
                        "the asset hint is wrong, waiting for the central directory: {error}"
                    );
                    self.queue.withdraw(&everything);
                    self.ask_for_directory()
                }
                Err(error) => {
                    tracing::warn!("{error}; fetching the assets again");
                    self.queue.forget(&everything);
                    self.queue.enqueue(ASSETS, &everything, Accounting::Counted);
                    Phase::Assets {
                        directory,
                        textures,
                        everything,
                        hinted,
                    }
                }
            },
            Phase::Delivered => Phase::Delivered,
        }
    }

    fn directory(
        &mut self,
        read: &impl Fn(Range<u64>) -> Result<Vec<u8>, String>,
        hinted: Option<(FontHint, Vec<Range<u64>>)>,
    ) -> Phase {
        let parsed = read(self.tail.clone()).and_then(|bytes| {
            if verify(&self.directory_artifact, &bytes) {
                Directory::parse(&bytes, self.tail.start).map_err(|error| error.to_string())
            } else {
                Err("the central directory fails its SHA-1".to_owned())
            }
        });
        let directory = match parsed {
            Ok(directory) => directory,
            Err(error) => {
                tracing::warn!("{error}; fetching it again");
                self.queue.forget(std::slice::from_ref(&self.tail));
                self.queue.enqueue(
                    DIRECTORY,
                    std::slice::from_ref(&self.tail),
                    Accounting::Counted,
                );
                return Phase::Directory { hinted };
            }
        };
        match hinted {
            Some((hint, _)) if hint.agrees_with(&directory) => self.assets(directory),
            Some((_, spans)) => {
                tracing::warn!(
                    "the font hint disagrees with the central directory; dropping what it fetched"
                );
                self.queue.forget(&spans);
                self.font_definitions(directory)
            }
            None => self.font_definitions(directory),
        }
    }

    fn font_definitions(&mut self, directory: Directory) -> Phase {
        let spans = directory.spans(is_font_definition);
        self.queue.enqueue(FONTS, &spans, Accounting::Counted);
        Phase::FontDefinitions { directory, spans }
    }

    fn hinted_fonts(
        &mut self,
        hint: FontHint,
        spans: Vec<Range<u64>>,
        read: &impl Fn(Range<u64>) -> Result<Vec<u8>, String>,
        stepped: &mut Stepped,
    ) -> Phase {
        let assets_hinted = self.reach == Reach::Web && !hint.assets.is_empty();
        match unpack(read, &hint.directory(), &spans, |_| true) {
            Ok(files) => {
                tracing::info!(files = files.len(), "fonts arrived where the hint put them");
                stepped.fonts = Some(files);
                self.fonts_delivered = assets_hinted;
                if assets_hinted {
                    Phase::Assets {
                        directory: hint.assets.directory(),
                        textures: hint.assets.textures(),
                        everything: hint.assets.spans(),
                        hinted: true,
                    }
                } else {
                    Phase::Directory {
                        hinted: Some((hint, spans)),
                    }
                }
            }
            Err(error) => {
                tracing::warn!(
                    "the font hint is wrong, waiting for the central directory: {error}"
                );
                if assets_hinted {
                    self.queue.withdraw(&hint.assets.spans());
                }
                self.queue.forget(&spans);
                self.ask_for_directory()
            }
        }
    }

    fn ask_for_directory(&mut self) -> Phase {
        self.queue.enqueue(
            DIRECTORY,
            std::slice::from_ref(&self.tail),
            Accounting::Counted,
        );
        Phase::Directory { hinted: None }
    }

    fn assets(&mut self, directory: Directory) -> Phase {
        let reach = self.reach;
        let textures = directory.spans(|name| reach.wants(name) && is_texture(name));
        let everything = directory.spans(|name| reach.wants(name));
        self.queue.enqueue(TEXTURES, &textures, Accounting::Counted);
        self.queue.enqueue(ASSETS, &everything, Accounting::Counted);
        Phase::Assets {
            directory,
            textures,
            everything,
            hinted: false,
        }
    }
}

fn unpack(
    read: &impl Fn(Range<u64>) -> Result<Vec<u8>, String>,
    directory: &Directory,
    spans: &[Range<u64>],
    pick: impl FnMut(&str) -> bool,
) -> Result<Files, String> {
    let chunks = spans
        .iter()
        .map(|span| Ok((span.start, read(span.clone())?)))
        .collect::<Result<Vec<_>, String>>()?;
    let views: Vec<(u64, &[u8])> = chunks
        .iter()
        .map(|(start, bytes)| (*start, bytes.as_slice()))
        .collect();
    directory
        .unpack(&views, pick)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Cursor, Write};

    use zip::CompressionMethod;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::{data_digest, directory_digest, sha1_hex};

    pub(crate) struct Fetched {
        pub(crate) requests: Vec<Range<u64>>,
        pub(crate) files: Files,
        fonts_handed_out: usize,
    }

    impl Fetched {
        pub(crate) fn bytes(&self) -> u64 {
            self.requests
                .iter()
                .map(|range| range.end - range.start)
                .sum()
        }

        fn asked_for(&self, span: &Range<u64>) -> bool {
            self.requests
                .iter()
                .any(|range| range.start < span.end && span.start < range.end)
        }
    }

    pub(crate) fn fetch(jar: &[u8], release: &'static Release<'static>, reach: Reach) -> Fetched {
        let mut plan = Plan::reaching(release, Ranges::default(), reach);
        let mut fetched = Fetched {
            requests: Vec::new(),
            files: Files::new(),
            fonts_handed_out: 0,
        };
        for _ in 0..10_000 {
            for chunk in plan.claim(WORKERS) {
                fetched.requests.push(chunk.range.clone());
                plan.settle(&chunk, chunk.range.end);
            }
            let mut stepped = Stepped::default();
            plan.advance(
                |span| Ok(jar[span.start as usize..span.end as usize].to_vec()),
                &mut |_: &str| true,
                &mut stepped,
            );
            fetched.fonts_handed_out += usize::from(stepped.fonts.is_some());
            if let Some(files) = stepped.assets {
                fetched.files = files;
            }
            if plan.is_delivered() {
                return fetched;
            }
        }
        panic!("the plan never delivered");
    }

    fn web_jar() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let noise = |seed: u32, len: usize| -> Vec<u8> {
            let mut state = seed;
            (0..len)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 24) as u8
                })
                .collect()
        };
        let mut file = |name: &str, options, bytes: &[u8]| {
            zip.start_file(name, options).unwrap();
            zip.write_all(bytes).unwrap();
        };
        file("net/minecraft/Main.class", deflated, &noise(1, 100_000));
        file(
            "assets/minecraft/models/block/stone.json",
            deflated,
            &noise(2, 30_000),
        );
        file(
            "assets/minecraft/textures/gui/widgets.png",
            deflated,
            &noise(3, 80_000),
        );
        file(
            "assets/minecraft/textures/block/stone.png",
            deflated,
            &noise(4, 40_000),
        );
        file(
            "assets/minecraft/font/default.json",
            stored,
            br#"{"providers":[{"type":"bitmap","file":"minecraft:font/ascii.png","ascent":7,"chars":["a"]}]}"#,
        );
        file(
            "assets/minecraft/textures/font/ascii.png",
            deflated,
            &noise(5, 5_000),
        );
        file("assets/minecraft/lang/en_us.json", stored, br#"{"a":"b"}"#);
        file("net/minecraft/Other.class", deflated, &noise(6, 150_000));
        drop(file);
        zip.finish().unwrap().into_inner()
    }

    fn release_of(jar: &[u8], hint: String) -> &'static Release<'static> {
        let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
        let (directory_sha1, directory_size) = directory_digest(jar).unwrap();
        let (data_sha1, data_size) = data_digest(jar).unwrap();
        let url = "http://jar.test/client.jar";
        Box::leak(Box::new(Release {
            id: "sample",
            jar: Artifact {
                url,
                sha1: leak(sha1_hex(jar)),
                size: jar.len() as u64,
            },
            directory: Artifact {
                url,
                sha1: leak(directory_sha1),
                size: directory_size,
            },
            data: Artifact {
                url,
                sha1: leak(data_sha1),
                size: data_size,
            },
            json: Artifact {
                url: "http://jar.test/sample.json",
                sha1: "",
                size: 0,
            },
            font_hint: leak(hint),
        }))
    }

    fn names(files: &Files) -> Vec<&str> {
        let mut names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn the_web_plan_with_a_hint_skips_the_directory_and_the_folders_it_never_reads() {
        let jar = web_jar();
        let hint = FontHint::of(&jar, &sha1_hex(&jar)).unwrap();
        let release = release_of(&jar, serde_json::to_string(&hint).unwrap());
        let directory = Directory::of(&jar).unwrap();
        let gui = directory
            .spans(|name| name.contains("/gui/"))
            .pop()
            .unwrap();

        let web = fetch(&jar, release, Reach::Web);

        assert_eq!(
            names(&web.files),
            [
                "minecraft/font/default.json",
                "minecraft/lang/en_us.json",
                "minecraft/models/block/stone.json",
                "minecraft/textures/block/stone.png",
                "minecraft/textures/font/ascii.png",
            ]
        );
        assert!(!web.asked_for(&(directory.start()..jar.len() as u64)));
        assert!(!web.asked_for(&gui));
        let whole = fetch(&jar, release, Reach::Whole);
        assert!(whole.asked_for(&gui));
        assert!(whole.bytes() - web.bytes() > 80_000);
    }

    #[test]
    fn a_hint_that_is_wrong_falls_back_to_the_directory() {
        let jar = web_jar();
        let hint = FontHint::of(&jar, &sha1_hex(&jar)).unwrap();
        let mut value = serde_json::to_value(&hint).unwrap();
        value["assets"]["files"][0][3] = 1.into();
        let release = release_of(&jar, value.to_string());
        let directory = Directory::of(&jar).unwrap();

        let web = fetch(&jar, release, Reach::Web);

        assert!(web.asked_for(&(directory.start()..jar.len() as u64)));
        assert_eq!(web.files.len(), 5);
        assert_eq!(
            web.fonts_handed_out, 1,
            "the fonts are not handed out twice"
        );
    }

    #[test]
    fn a_hint_with_an_impossible_entry_size_falls_back_to_the_directory() {
        let jar = web_jar();
        let hint = FontHint::of(&jar, &sha1_hex(&jar)).unwrap();
        let mut value = serde_json::to_value(&hint).unwrap();
        value["assets"]["files"][0][5] = u64::MAX.into();
        let release = release_of(&jar, value.to_string());
        let directory = Directory::of(&jar).unwrap();

        let web = fetch(&jar, release, Reach::Web);

        assert!(web.asked_for(&(directory.start()..jar.len() as u64)));
        assert_eq!(web.files.len(), 5);
    }

    #[test]
    fn a_hint_made_for_another_selection_is_not_used_for_assets() {
        let jar = web_jar();
        let hint = FontHint::of(&jar, &sha1_hex(&jar)).unwrap();
        let mut value = serde_json::to_value(&hint).unwrap();
        value["assets"]["rule"] = "another".into();
        let release = release_of(&jar, value.to_string());
        let directory = Directory::of(&jar).unwrap();

        let web = fetch(&jar, release, Reach::Web);

        assert!(web.asked_for(&(directory.start()..jar.len() as u64)));
        assert_eq!(web.files.len(), 5);
    }

    #[test]
    fn withdrawing_part_of_a_chunk_frees_the_rest_of_it_to_be_asked_for_again() {
        let mut queue = Queue::default();
        let (whole, withdrawn, rest) = (100..200, 150..200, 100..150);
        queue.enqueue(ASSETS, &[whole], Accounting::Counted);
        queue.withdraw(&[withdrawn]);
        assert!(queue.next().is_none());
        queue.enqueue(DIRECTORY, &[rest], Accounting::Counted);
        assert_eq!(queue.next().unwrap().range, 100..150);
    }

    #[test]
    fn withdrawn_work_leaves_neither_chunks_nor_totals() {
        let mut queue = Queue::default();
        queue.enqueue(ASSETS, &[100..200, 5_000..6_000], Accounting::Counted);
        let withdrawn = 100..200;
        queue.withdraw(&[withdrawn]);
        assert_eq!(queue.next().unwrap().range, 5_000..6_000);
        assert!(queue.next().is_none());
        assert_eq!(queue.counted.len(), 1_000);
    }

    #[test]
    fn ranges_join_split_and_report_gaps() {
        let mut ranges = Ranges::default();
        ranges.insert(10..20);
        ranges.insert(30..40);
        ranges.insert(20..25);
        assert_eq!(ranges.0, [10..25, 30..40]);
        assert_eq!(ranges.gaps(&(0..50)), [0..10, 25..30, 40..50]);
        ranges.insert(24..31);
        let merged = 10..40;
        assert_eq!(ranges.0, [merged]);
        ranges.remove(&(15..18));
        assert_eq!(ranges.0, [10..15, 18..40]);
        assert!(ranges.covers(&[18..40, 11..12]));
        let uncovered = 14..19;
        assert!(!ranges.covers(&[uncovered]));
    }

    #[test]
    fn the_queue_hands_out_chunks_by_group_then_offset_and_takes_back_the_rest() {
        let resumed = 100..200;
        let mut queue = Queue::resume(Ranges(vec![resumed]));
        let assets = 0..(3 << 20);
        queue.enqueue(ASSETS, &[assets], Accounting::Counted);
        queue.enqueue(
            DIRECTORY,
            &[50..150, 5 << 20..(5 << 20) + 10],
            Accounting::Counted,
        );

        let first = queue.next().unwrap();
        assert_eq!(
            first,
            Chunk {
                group: DIRECTORY,
                range: 5 << 20..(5 << 20) + 10
            }
        );
        queue.release(&first, (5 << 20) + 4);
        assert_eq!(
            queue.next().unwrap().range,
            (5 << 20) + 4..(5 << 20) + 10,
            "a failed chunk comes back ahead of lower groups"
        );
        assert_eq!(queue.next().unwrap().range, 0..100);
        assert_eq!(queue.next().unwrap().range, 200..200 + (1 << 20));
    }
}
