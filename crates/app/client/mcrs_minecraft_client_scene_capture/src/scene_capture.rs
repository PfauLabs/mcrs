use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::tasks::futures::check_ready;
use bevy::tasks::{IoTaskPool, Task};
use bevy::time::common_conditions::on_real_timer;

use crate::scene_record::{PlaceFrame, SceneRecord, place_recorded_entities};
use mcrs_minecraft_client_camera::PlayerCamera;
use mcrs_minecraft_client_capture::Settle;
use mcrs_minecraft_client_light::Unsettled;
use mcrs_minecraft_client_terrain::streaming::Streaming;

const REQUEST: &str = "request";

const REQUEST_POLL: Duration = Duration::from_millis(100);

const SETTLE: Duration = Duration::from_millis(40 * 50);

const SETTLE_TIMEOUT: Duration = Duration::from_secs(60);

pub struct SceneCapturePlugin {
    pub dir: PathBuf,
    pub size: UVec2,
    pub record: Option<PathBuf>,
}

impl Plugin for SceneCapturePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(FrameTarget {
            dir: self.dir.clone(),
            size: self.size,
            target: None,
        })
        .insert_resource(RequestFile {
            path: Some(self.dir.join(REQUEST)),
            read: None,
        })
        .init_resource::<Pending>()
        .add_message::<PlaceFrame>()
        .add_message::<Unsettled>()
        .add_systems(PostStartup, aim_at_image)
        .add_systems(
            Update,
            (
                start_request_read.run_if(
                    on_real_timer(REQUEST_POLL)
                        .and_then(frame_idle)
                        .and_then(not(request_read_in_flight)),
                ),
                finish_request_read.run_if(request_read_in_flight),
                shoot_settled.run_if(frame_pending),
            )
                .chain(),
        );
        if let Some(path) = &self.record {
            match SceneRecord::read(path) {
                Ok(record) => {
                    app.insert_resource(record).add_systems(
                        Update,
                        place_recorded_entities
                            .run_if(on_message::<PlaceFrame>)
                            .after(finish_request_read)
                            .before(shoot_settled),
                    );
                }
                Err(error) => {
                    error!(path = %path.display(), %error, "cannot read the scene record");
                }
            }
        }
    }
}

#[derive(Resource)]
struct FrameTarget {
    dir: PathBuf,
    size: UVec2,
    target: Option<Handle<Image>>,
}

#[derive(Resource)]
struct RequestFile {
    path: Option<PathBuf>,
    read: Option<Task<RequestRead>>,
}

struct RequestRead {
    path: PathBuf,
    frame: Option<FrameRequest>,
}

struct FrameRequest {
    place: PlaceFrame,
    pending: String,
}

impl FrameRequest {
    fn read(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let name = text.trim();
        if !is_frame_name(name) {
            return None;
        }
        Some(Self {
            place: PlaceFrame(name.to_owned()),
            pending: name.to_owned(),
        })
    }
}

#[derive(Resource, Default)]
struct Pending {
    frame: Option<String>,
    settle: Settle,
    shooting: bool,
    last_shot: Option<Vec<u8>>,
    first_shot: Option<Duration>,
}

fn aim_at_image(
    capture: ResMut<FrameTarget>,
    mut camera: Single<&mut RenderTarget, With<PlayerCamera>>,
    mut images: ResMut<Assets<Image>>,
) {
    let handle =
        mcrs_minecraft_client_capture::aim_at_image(capture.size, &mut camera, &mut images);
    if let Err(error) = std::fs::create_dir_all(&capture.dir) {
        error!(dir = %capture.dir.display(), %error, "cannot create the scene frame directory");
    }
    info!(dir = %capture.dir.display(), size = ?capture.size, "drawing scene frames off screen");
    capture
        .map_unchanged(|capture| &mut capture.target)
        .set_if_neq(Some(handle));
}

fn frame_idle(pending: Res<Pending>) -> bool {
    pending.frame.is_none()
}

fn frame_pending(pending: Res<Pending>) -> bool {
    pending.frame.is_some()
}

fn request_read_in_flight(request: Res<RequestFile>) -> bool {
    request.read.is_some()
}

fn start_request_read(mut request: ResMut<RequestFile>) {
    let Some(path) = request.path.take() else {
        return;
    };
    request.read = Some(IoTaskPool::get().spawn(async move {
        let frame = FrameRequest::read(&path);
        RequestRead { path, frame }
    }));
}

fn finish_request_read(
    mut request: ResMut<RequestFile>,
    mut places: MessageWriter<PlaceFrame>,
    mut pending: ResMut<Pending>,
) {
    let Some(read) = request.read.as_mut().and_then(check_ready) else {
        return;
    };
    request.read = None;
    request
        .reborrow()
        .map_unchanged(|request| &mut request.path)
        .set_if_neq(Some(read.path));
    let Some(frame) = read.frame else {
        return;
    };
    info!(frame = frame.pending.as_str(), "scene frame requested");
    places.write(frame.place);
    *pending = Pending {
        frame: Some(frame.pending),
        ..Pending::default()
    };
}

fn is_frame_name(name: &str) -> bool {
    !name.is_empty()
        && Path::new(name).file_name() == Some(name.as_ref())
        && !name.ends_with(".partial")
        && !name.ends_with(".unsettled")
}

fn shoot_settled(
    mut commands: Commands,
    capture: Res<FrameTarget>,
    streaming: Streaming,
    time: Res<Time<Real>>,
    mut unsettled: MessageReader<Unsettled>,
    mut pending: ResMut<Pending>,
) {
    if pending.frame.is_none() || pending.shooting {
        unsettled.clear();
        return;
    }
    let now = time.elapsed();
    let quiet = pending.settle.observe(now, &streaming, &mut unsettled);
    if quiet.is_none_or(|quiet| quiet < SETTLE) {
        return;
    }
    let (Some(frame), Some(target)) = (pending.frame.clone(), capture.target.clone()) else {
        return;
    };
    pending.shooting = true;
    pending.first_shot.get_or_insert(now);
    let dir = capture.dir.clone();
    commands.spawn(Screenshot::image(target)).observe(
        move |captured: On<ScreenshotCaptured>,
              time: Res<Time<Real>>,
              mut pending: ResMut<Pending>| {
            if pending.last_shot != captured.image.data {
                let started = pending.first_shot.unwrap_or_default();
                if time.elapsed().saturating_sub(started) > SETTLE_TIMEOUT {
                    error!(frame, "the frame did not settle in {SETTLE_TIMEOUT:?}");
                    let marker = dir.join(format!("{frame}.unsettled"));
                    if let Err(error) = std::fs::write(&marker, "") {
                        error!("cannot write {}: {error}", marker.display());
                    }
                    remove_request(&dir);
                    *pending = Pending::default();
                    return;
                }
                pending.last_shot.clone_from(&captured.image.data);
                pending.shooting = false;
                pending.settle.restart();
                return;
            }
            write_frame(&dir, &frame, &captured.image);
            *pending = Pending::default();
        },
    );
}

fn remove_request(dir: &Path) {
    if let Err(error) = std::fs::remove_file(dir.join(REQUEST)) {
        error!(%error, "cannot clear the scene frame request");
    }
}

fn write_frame(dir: &Path, frame: &str, image: &Image) {
    let image = match image.clone().try_into_dynamic() {
        Ok(image) => image.into_rgb8(),
        Err(error) => {
            error!(frame, %error, "cannot convert the scene frame");
            remove_request(dir);
            return;
        }
    };
    let partial = dir.join(format!("{frame}.partial.png"));
    let done = dir.join(format!("{frame}.png"));
    if let Err(error) = image.save(&partial) {
        error!(path = %partial.display(), %error, "cannot write the scene frame");
        remove_request(dir);
        return;
    }
    remove_request(dir);
    match std::fs::rename(&partial, &done) {
        Ok(()) => info!(path = %done.display(), "scene frame written"),
        Err(error) => error!(path = %done.display(), %error, "cannot move the scene frame"),
    }
}
