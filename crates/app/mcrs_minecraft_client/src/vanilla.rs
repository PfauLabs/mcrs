use std::fmt::Write;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::asset::io::memory::Dir;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use mcrs_engine_link::{Stage, Step, TaskEnd, TaskId, TaskOutcome};
use mcrs_minecraft_client_jar::{
    self as client_jar, Files, PinnedGroup, PinnedLayer, Stepped, is_resource,
};

use mcrs_minecraft_font::{ClientLanguage, Font, FontError, FontOptions, ImageSource, Span};
use mcrs_minecraft_gui_atlas::inflate_zip;
use mcrs_minecraft_gui_primitives::draw_centered_text;
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_resource_set::active_resource_set::{ActiveResourceSet, load_on_enter};
use mcrs_minecraft_resource_set::resource_set::{ResourcePack, ResourceSet};
use mcrs_minecraft_resource_set::vanilla_source::fill;

const BAR_WIDTH: f32 = 400.0;
const TEXT_SCALE: f32 = 2.0;
const WHITE: u32 = 0xFFFF_FFFF;
const GRAY: u32 = 0xFFA0_A0A0;
const PINNED_LAYER_DEADLINE: Duration = Duration::from_secs(120);

#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VanillaAssets {
    #[default]
    Fetching,
    Ready,
}

#[derive(Resource, Clone, Debug)]
pub struct AssetObjects(pub String);

impl Default for AssetObjects {
    fn default() -> Self {
        Self(client_jar::OBJECTS.to_owned())
    }
}

#[derive(Resource)]
struct Fetch(Fetcher, Arc<AtomicBool>);

#[derive(Resource, Default)]
pub struct Loading {
    done: u64,
    total: u64,
    status: String,
    fonts: Option<Files>,
    unpacked_at: Option<Duration>,
    index_settled: bool,
    bedrock_settled: bool,
}

impl Loading {
    pub fn done(&self) -> u64 {
        self.done
    }

    pub fn total(&self) -> u64 {
        self.total
    }

    fn settled(&self, group: PinnedGroup) -> bool {
        match group {
            PinnedGroup::Index => self.index_settled,
            PinnedGroup::Bedrock => self.bedrock_settled,
        }
    }

    fn settled_mut(&mut self, group: PinnedGroup) -> &mut bool {
        match group {
            PinnedGroup::Index => &mut self.index_settled,
            PinnedGroup::Bedrock => &mut self.bedrock_settled,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
struct Fetcher(mcrs_engine_link::Link<AssetStage>);

#[cfg(not(target_family = "wasm"))]
impl Fetcher {
    fn new(stage: AssetStage) -> Self {
        Self(mcrs_engine_link::Link::new(
            stage,
            mcrs_engine_link::Placement::Thread,
        ))
    }

    fn outputs(&mut self) -> impl Iterator<Item = Fetched> + '_ {
        self.0.outputs()
    }
}

#[cfg(target_family = "wasm")]
struct Fetcher {
    stage: AssetStage,
    end: mcrs_engine_link::InlineEnd<AssetStage>,
}

#[cfg(target_family = "wasm")]
impl Fetcher {
    fn new(stage: AssetStage) -> Self {
        Self {
            stage,
            end: mcrs_engine_link::InlineEnd::new(),
        }
    }

    fn outputs(&mut self) -> impl Iterator<Item = Fetched> + '_ {
        self.end.step(&mut self.stage)
    }
}

pub fn register(app: &mut App, packs: Vec<ResourcePack>) {
    let objects = app.world().get_resource::<AssetObjects>().cloned();
    let objects = objects.unwrap_or_default().0;
    let root = Dir::default();
    load_on_enter(app, VanillaAssets::Ready, root.clone(), packs);
    let abandoned = Arc::new(AtomicBool::new(false));
    let stage = AssetStage::new(root, objects, Arc::clone(&abandoned));
    app.insert_resource(Fetch(Fetcher::new(stage), abandoned))
        .init_resource::<Loading>()
        .add_systems(
            Update,
            load_text.run_if(resource_added::<ActiveResourceSet>),
        );
}

type Pick = fn(&str) -> bool;

enum Fetched {
    Progress {
        done: u64,
        total: u64,
        status: String,
    },
    Fonts(Files),
    Unpacked,
    LayerSettled(PinnedGroup),
    Failed(String),
    Done,
}

enum Task {
    Layer(PinnedLayer),
    #[cfg(target_family = "wasm")]
    Stepped(Box<client_jar::Download<Pick>>, Stepped),
}

enum Downloading {
    Ready(Box<client_jar::Download<Pick>>),
    #[cfg(target_family = "wasm")]
    Busy,
    Failed(String),
    Over,
}

struct Pinned {
    group: PinnedGroup,
    layer: Layer,
}

enum Layer {
    Unstarted,
    Open(TaskId),
    Held(PinnedLayer),
    Lost(String),
    Settled,
}

#[derive(Default)]
struct Counts {
    done: u64,
    total: u64,
    total_known: bool,
    status: String,
}

struct AssetStage {
    root: Dir,
    downloading: Downloading,
    objects: String,
    pinned: [Pinned; 2],
    abandoned: Arc<AtomicBool>,
    received: Arc<AtomicU64>,
    jar: Counts,
    reported: Counts,
    #[cfg(target_family = "wasm")]
    stepped: Option<Stepped>,
    unpacked: bool,
}

impl AssetStage {
    fn new(root: Dir, objects: String, abandoned: Arc<AtomicBool>) -> Self {
        Self {
            root,
            abandoned,
            downloading: Downloading::Ready(Box::new(client_jar::Download::new(is_resource))),
            objects,
            pinned: PinnedGroup::ALL.map(|group| Pinned {
                group,
                layer: Layer::Unstarted,
            }),
            received: Arc::new(AtomicU64::new(0)),
            jar: Counts::default(),
            reported: Counts::default(),
            #[cfg(target_family = "wasm")]
            stepped: None,
            unpacked: false,
        }
    }

    fn deliver(&mut self, stepped: Stepped, step: &mut Step<'_, Self>) {
        let Stepped {
            done,
            total,
            total_known,
            status,
            fonts,
            assets,
        } = stepped;
        self.jar = Counts {
            done,
            total,
            total_known,
            status,
        };
        if let Some(fonts) = fonts {
            step.emit(Fetched::Fonts(fonts));
        }
        if let Some(files) = assets {
            fill(&self.root, files);
            self.unpacked = true;
            step.emit(Fetched::Unpacked);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn step_download(&mut self, step: &mut Step<'_, Self>) {
        let Downloading::Ready(download) = &mut self.downloading else {
            return;
        };
        if download.is_finished() {
            return;
        }
        match download.step() {
            Ok(stepped) => self.deliver(stepped, step),
            Err(error) => self.downloading = Downloading::Failed(error.to_string()),
        }
    }

    #[cfg(target_family = "wasm")]
    fn step_download(&mut self, step: &mut Step<'_, Self>) {
        if let Some(stepped) = self.stepped.take() {
            self.deliver(stepped, step);
        }
        if !matches!(&self.downloading, Downloading::Ready(download) if !download.is_finished()) {
            return;
        }
        let Downloading::Ready(mut download) =
            mem::replace(&mut self.downloading, Downloading::Busy)
        else {
            return;
        };
        let end = step.begin_task();
        wasm_bindgen_futures::spawn_local(async move {
            let stepped = download.step().await;
            end.finish(Task::Stepped(download, stepped));
        });
    }

    fn report(&mut self, step: &mut Step<'_, Self>) {
        if !self.jar.total_known {
            return;
        }
        let received = self.received.load(Ordering::Relaxed);
        let done = self.jar.done + received;
        let total = self.jar.total
            + if self.layers_settled() {
                received
            } else {
                objects_total()
            };
        if (done, total) == (self.reported.done, self.reported.total)
            && self.jar.status == self.reported.status
        {
            return;
        }
        self.reported = Counts {
            total_known: true,
            done,
            total,
            status: self.jar.status.clone(),
        };
        step.emit(Fetched::Progress {
            done,
            total,
            status: self.jar.status.clone(),
        });
    }

    fn start_layers(&mut self, step: &mut Step<'_, Self>) {
        for Pinned { group, layer } in &mut self.pinned {
            if !matches!(layer, Layer::Unstarted) {
                continue;
            }
            let end = step.begin_task();
            *layer = Layer::Open(end.id());
            fetch_pinned(
                end,
                *group,
                self.objects.clone(),
                Arc::clone(&self.received),
            );
        }
    }

    fn settle_layers(&mut self, step: &mut Step<'_, Self>) {
        if !self.unpacked {
            return;
        }
        for Pinned { group, layer } in &mut self.pinned {
            let name = group_name(*group);
            match mem::replace(layer, Layer::Settled) {
                Layer::Held(_) if self.abandoned.load(Ordering::Relaxed) => {
                    warn!("the client keeps to the jar: {name} came after the assets were used");
                }
                Layer::Held(files) => fill_layer(&self.root, *group, files),
                Layer::Lost(error) => warn!("the client keeps to the jar for {name}: {error}"),
                other => {
                    *layer = other;
                    continue;
                }
            }
            step.emit(Fetched::LayerSettled(*group));
        }
    }

    fn layers_settled(&self) -> bool {
        self.pinned
            .iter()
            .all(|pinned| matches!(pinned.layer, Layer::Settled))
    }

    fn open_layer(&mut self, task: TaskId) -> Option<&mut Layer> {
        self.pinned
            .iter_mut()
            .map(|pinned| &mut pinned.layer)
            .find(|layer| matches!(layer, Layer::Open(open) if *open == task))
    }

    fn run(&mut self, step: &mut Step<'_, Self>) {
        self.start_layers(step);
        self.step_download(step);
        self.settle_layers(step);
        self.report(step);
        if self.is_downloaded() && self.layers_settled() {
            step.emit(Fetched::Done);
            self.downloading = Downloading::Over;
        }
    }

    fn is_downloaded(&self) -> bool {
        matches!(&self.downloading, Downloading::Ready(download) if download.is_finished())
    }
}

impl Stage for AssetStage {
    const NAME: &'static str = "client jar";

    type Input = ();
    type Output = Fetched;
    type TaskOutput = Task;

    fn receive(&mut self, (): ()) {}

    fn finish(&mut self, outcome: TaskOutcome<Task>) {
        match outcome {
            TaskOutcome::Finished {
                id,
                output: Task::Layer(files),
            } => {
                if let Some(layer) = self.open_layer(id) {
                    *layer = Layer::Held(files);
                }
            }
            #[cfg(target_family = "wasm")]
            TaskOutcome::Finished {
                output: Task::Stepped(download, stepped),
                ..
            } => {
                self.downloading = Downloading::Ready(download);
                self.stepped = Some(stepped);
            }
            TaskOutcome::Dropped { id } => {
                if let Some(layer) = self.open_layer(id) {
                    *layer = Layer::Lost("the pinned file fetch panicked".to_owned());
                } else {
                    self.downloading = Downloading::Failed("the download stopped".to_owned());
                }
            }
        }
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run(step))).is_err() {
            self.downloading = Downloading::Failed("the asset download panicked".to_owned());
        }
        if let Downloading::Failed(error) = &mut self.downloading {
            step.emit(Fetched::Failed(mem::take(error)));
            self.downloading = Downloading::Over;
        }
    }

    fn has_work(&self) -> bool {
        matches!(&self.downloading, Downloading::Ready(download) if !download.is_finished())
    }
}

#[cfg(not(target_family = "wasm"))]
fn objects_total() -> u64 {
    0
}

#[cfg(target_family = "wasm")]
fn objects_total() -> u64 {
    client_jar::web_objects_size()
}

#[cfg(not(target_family = "wasm"))]
fn fetch_pinned(
    end: TaskEnd<Task>,
    group: PinnedGroup,
    objects: String,
    _received: Arc<AtomicU64>,
) {
    let spawned = std::thread::Builder::new()
        .name("pinned files".to_owned())
        .spawn(move || end.finish(Task::Layer(client_jar::pinned_assets(group, &objects))));
    if let Err(error) = spawned {
        warn!("the pinned file thread did not start: {error}");
    }
}

#[cfg(target_family = "wasm")]
fn fetch_pinned(end: TaskEnd<Task>, group: PinnedGroup, objects: String, received: Arc<AtomicU64>) {
    wasm_bindgen_futures::spawn_local(async move {
        end.finish(Task::Layer(
            client_jar::pinned_assets(group, &objects, &received).await,
        ));
    });
}

#[derive(Debug, PartialEq, Eq)]
enum LayerWait {
    Waiting,
    Settled,
    Late,
}

fn layer_wait(settled: bool, waited: Duration, deadline: Duration) -> LayerWait {
    if settled {
        LayerWait::Settled
    } else if waited > deadline {
        LayerWait::Late
    } else {
        LayerWait::Waiting
    }
}

fn group_name(group: PinnedGroup) -> &'static str {
    match group {
        PinnedGroup::Index => "the pinned font and title files",
        PinnedGroup::Bedrock => "the pinned Bedrock files",
    }
}

fn fill_layer(root: &Dir, group: PinnedGroup, layer: PinnedLayer) {
    match group {
        PinnedGroup::Index => {
            for failure in &layer.failures {
                warn!("{} keeps to the jar: {}", failure.path, failure.reason);
            }
        }
        PinnedGroup::Bedrock => {
            if let Some(first) = layer.failures.first() {
                warn!(
                    "no Bedrock file is used, {} failed, first {}: {}",
                    layer.failures.len(),
                    first.path,
                    first.reason
                );
            }
        }
    }
    fill(root, layer.files);
}

pub struct VanillaAssetsPlugin;

impl Plugin for VanillaAssetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<VanillaAssets>()
            .add_systems(OnEnter(VanillaAssets::Fetching), spawn_overlay)
            .add_systems(
                Update,
                (
                    poll_fetch.run_if(resource_exists::<Fetch>),
                    (
                        load_font.run_if(not(resource_exists::<LoadingFont>)),
                        draw_progress,
                    )
                        .chain()
                        .run_if(in_state(VanillaAssets::Fetching)),
                )
                    .chain(),
            );
    }
}

fn poll_fetch(
    mut fetch: ResMut<Fetch>,
    mut loading: ResMut<Loading>,
    time: Res<Time<Real>>,
    state: Res<State<VanillaAssets>>,
    mut next: ResMut<NextState<VanillaAssets>>,
    mut commands: Commands,
) {
    for fetched in fetch.0.outputs() {
        match fetched {
            Fetched::Progress {
                done,
                total,
                status,
            } => {
                let mut loading = loading.reborrow();
                loading
                    .reborrow()
                    .map_unchanged(|l| &mut l.done)
                    .set_if_neq(done);
                loading
                    .reborrow()
                    .map_unchanged(|l| &mut l.total)
                    .set_if_neq(total);
                loading.map_unchanged(|l| &mut l.status).set_if_neq(status);
            }
            Fetched::Fonts(files) => {
                loading
                    .reborrow()
                    .map_unchanged(|l| &mut l.fonts)
                    .set_if_neq(Some(files));
            }
            Fetched::Unpacked => {
                loading
                    .reborrow()
                    .map_unchanged(|l| &mut l.unpacked_at)
                    .set_if_neq(Some(time.elapsed()));
            }
            Fetched::LayerSettled(group) => {
                loading
                    .reborrow()
                    .map_unchanged(|l| l.settled_mut(group))
                    .set_if_neq(true);
            }
            Fetched::Failed(error) => {
                error!("the vanilla assets did not arrive: {error}");
                loading
                    .reborrow()
                    .map_unchanged(|l| &mut l.status)
                    .set_if_neq(error);
            }
            Fetched::Done => commands.remove_resource::<Fetch>(),
        }
    }
    if *state.get() != VanillaAssets::Fetching {
        return;
    }
    let Some(at) = loading.unpacked_at else {
        return;
    };
    match layer_wait(
        PinnedGroup::ALL.iter().all(|&group| loading.settled(group)),
        time.elapsed().saturating_sub(at),
        PINNED_LAYER_DEADLINE,
    ) {
        LayerWait::Waiting => {}
        LayerWait::Settled => next.set(VanillaAssets::Ready),
        LayerWait::Late => {
            fetch.1.store(true, Ordering::Relaxed);
            for group in PinnedGroup::ALL {
                if !loading.settled(group) {
                    warn!(
                        "the client keeps to the jar: {} took over {PINNED_LAYER_DEADLINE:?}",
                        group_name(group)
                    );
                }
            }
            next.set(VanillaAssets::Ready);
        }
    }
}

#[derive(Resource)]
struct LoadingFont {
    font: Font,
    pages: Vec<(usize, Handle<Image>)>,
}

fn load_font(
    mut loading: ResMut<Loading>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let Some(files) = loading.fonts.take() else {
        return;
    };
    match font_pages(files) {
        Ok((font, pages)) => commands.insert_resource(LoadingFont {
            font,
            pages: pages
                .into_iter()
                .map(|(source, page)| (source, images.add(page)))
                .collect(),
        }),
        Err(error) => warn!("the loading screen stays without text: {error}"),
    }
}

fn read_font(pack: &ResourceSet) -> Result<Font, FontError> {
    let (font, notices) = match Font::load(pack.files(), FontOptions::default(), inflate_zip) {
        Ok(loaded) => (Ok(loaded.font), loaded.notices),
        Err(failure) => (Err(failure.error), failure.notices),
    };
    for notice in &notices {
        warn!("{notice}");
    }
    font
}

fn load_text(pack: Res<ActiveResourceSet>, mut commands: Commands) {
    match read_font(&pack) {
        Ok(font) => commands.insert_resource(font),
        Err(error) => error!("the GUI and the world have no text: {error}"),
    }
    let language = match ClientLanguage::load(pack.files()) {
        Ok(loaded) => {
            for error in &loaded.skipped {
                warn!("{error}");
            }
            loaded.language
        }
        Err(error) => {
            error!("each text shows its translation key: {error}");
            ClientLanguage::default()
        }
    };
    commands.insert_resource(language);
}

fn font_pages(files: Files) -> Result<(Font, Vec<(usize, Image)>), String> {
    let pack = ResourceSet::from_files(files).map_err(|error| format!("the font pack: {error}"))?;
    let font = read_font(&pack).map_err(|error| error.to_string())?;
    let pages = font
        .bitmap_pages()
        .map(|(source, page)| {
            let (width, height) = page.size();
            let mut image = Image::new(
                Extent3d {
                    width: width.get(),
                    height: height.get(),
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                page.pixels().to_vec(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            );
            image.sampler = ImageSampler::nearest();
            (source, image)
        })
        .collect();
    Ok((font, pages))
}

#[derive(Component)]
struct ProgressFill;

#[derive(Component, Clone, Copy)]
enum Line {
    Amount,
    Status,
}

#[derive(Default)]
struct Shown {
    amount: String,
    status: String,
}

impl Shown {
    fn line(&mut self, line: Line) -> &mut String {
        match line {
            Line::Amount => &mut self.amount,
            Line::Status => &mut self.status,
        }
    }
}

fn spawn_overlay(mut commands: Commands) {
    let line = |line: Line| {
        (
            line,
            Node {
                width: Val::Px(BAR_WIDTH),
                height: Val::Px(10.0 * TEXT_SCALE),
                ..default()
            },
        )
    };
    commands.spawn((
        DespawnOnExit(VanillaAssets::Fetching),
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: Val::Px(8.0),
            ..default()
        },
        BackgroundColor(Color::srgb(0.08, 0.08, 0.1)),
        GlobalZIndex(i32::MAX),
        children![
            line(Line::Amount),
            (
                Node {
                    width: Val::Px(BAR_WIDTH),
                    height: Val::Px(4.0 * TEXT_SCALE),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.25, 0.25, 0.28)),
                children![(
                    ProgressFill,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                )],
            ),
            line(Line::Status),
        ],
    ));
}

#[derive(Default)]
struct Rate {
    at: f64,
    done: u64,
    bytes_per_second: f64,
}

impl Rate {
    const INTERVAL: f64 = 0.5;

    fn sample(&mut self, now: f64, done: u64) {
        if self.at == 0.0 {
            (self.at, self.done) = (now, done);
            return;
        }
        let elapsed = now - self.at;
        if elapsed < Self::INTERVAL {
            return;
        }
        let rate = done.saturating_sub(self.done) as f64 / elapsed;
        self.bytes_per_second = if self.bytes_per_second == 0.0 {
            rate
        } else {
            0.7 * self.bytes_per_second + 0.3 * rate
        };
        (self.at, self.done) = (now, done);
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "copies the text of a progress line into an owned span only on a frame where the text changes"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(1))]
fn draw_progress(
    loading: Res<Loading>,
    font: Option<Res<LoadingFont>>,
    time: Res<Time<Real>>,
    fill: Single<&mut Node, With<ProgressFill>>,
    lines: Query<(Entity, &Line)>,
    mut rate: Local<Rate>,
    mut shown: Local<Shown>,
    mut text: Local<String>,
    mut glyphs: Local<Vec<GuiQuad>>,
    mut commands: Commands,
) {
    let (done, total) = (loading.done, loading.total);
    rate.sample(time.elapsed_secs_f64(), done);
    let fraction = if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64).min(1.0)
    };
    fill.into_inner()
        .map_unchanged(|node| &mut node.width)
        .set_if_neq(Val::Percent(100.0 * fraction as f32));
    let Some(font) = font else {
        return;
    };
    for (entity, &line) in &lines {
        text.clear();
        let color = match line {
            Line::Amount => {
                let _ = write!(
                    text,
                    "{:.1} / {:.1} MB  {:.0}%",
                    done as f64 / 1e6,
                    total as f64 / 1e6,
                    100.0 * fraction
                );
                if rate.bytes_per_second > 0.0 {
                    let _ = write!(
                        text,
                        "  {:.1} MB/s  {:.0} s left",
                        rate.bytes_per_second / 1e6,
                        total.saturating_sub(done) as f64 / rate.bytes_per_second
                    );
                }
                WHITE
            }
            Line::Status => {
                text.push_str(&loading.status);
                GRAY
            }
        };
        let shown_line = shown.line(line);
        if *shown_line == *text {
            continue;
        }
        glyphs.clear();
        draw_centered_text(
            &font.font,
            (BAR_WIDTH / TEXT_SCALE) as i32 / 2,
            0,
            &[Span::new(text.as_str(), color)],
            &mut *glyphs,
        );
        commands
            .entity(entity)
            .despawn_children()
            .with_children(|row| {
                for glyph in glyphs.drain(..) {
                    if let Some(node) = glyph_node(&font, glyph) {
                        row.spawn(node);
                    }
                }
            });
        shown_line.clone_from(&text);
    }
}

fn glyph_node(font: &LoadingFont, quad: GuiQuad) -> Option<(Node, ImageNode)> {
    let GuiQuad::Glyph {
        pen,
        image,
        color,
        style,
        ..
    } = quad
    else {
        return None;
    };
    let ImageSource::Bitmap { source, texels } = image.source else {
        return None;
    };
    let (_, page) = font.pages.iter().find(|(page, _)| *page == source)?;
    let rect = image.strike(pen, style.weight);
    let [a, r, g, b] = color.to_be_bytes();
    Some((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(rect.min.x * TEXT_SCALE),
            top: Val::Px(rect.min.y * TEXT_SCALE),
            width: Val::Px(rect.width() * TEXT_SCALE),
            height: Val::Px(rect.height() * TEXT_SCALE),
            ..default()
        },
        ImageNode {
            image: page.clone(),
            rect: Some(texels),
            color: Color::srgba_u8(r, g, b, a),
            ..default()
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    mod layer_deadline {
        use super::*;

        #[test]
        fn a_silent_fetch_times_out() {
            let deadline = Duration::from_millis(20);
            assert_eq!(
                layer_wait(false, Duration::from_millis(10), deadline),
                LayerWait::Waiting
            );
            assert_eq!(
                layer_wait(false, Duration::from_millis(30), deadline),
                LayerWait::Late
            );
        }
    }

    mod jar {
        use super::*;
        use mcrs_minecraft_font::Weight;

        #[test]
        fn the_delivered_font_files_draw_the_progress_line() {
            let mut download = client_jar::Download::new(|_: &str| false);
            let mut delivered = None;
            while delivered.is_none() && !download.is_finished() {
                delivered = download.step().unwrap().fonts;
            }

            let (font, pages) = font_pages(delivered.expect("fonts are delivered")).unwrap();

            assert_eq!(pages.len(), 3);
            assert!(pages.iter().any(|(_, page)| page.width() == 128));
            for ch in "0123456789./ MB%".chars() {
                assert!(
                    font.advance(ch, Weight::Regular) > 0.0,
                    "{ch:?} has no advance"
                );
            }
        }
    }
}
