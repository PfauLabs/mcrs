use std::fmt;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{IoTaskPool, Task};
use objc2_foundation::{NSString, NSURL};
use objc2_metal::{
    MTLCaptureDescriptor, MTLCaptureDestination, MTLCaptureManager, MTLCreateSystemDefaultDevice,
};

use mcrs_minecraft_client_terrain::streaming::Streaming;

const FRAMES: u32 = 10;

#[derive(Resource)]
pub struct AutoTrace(pub Option<String>);

#[derive(Resource, Default)]
pub struct CaptureFrames(u32);

#[derive(Resource, Default)]
pub struct TraceRemoval(Option<Removal>);

struct Removal {
    path: PathBuf,
    task: Task<()>,
}

pub fn trace_due(
    auto: Res<AutoTrace>,
    keys: Res<ButtonInput<KeyCode>>,
    left: Res<CaptureFrames>,
    removal: Res<TraceRemoval>,
) -> bool {
    left.0 > 0 || removal.0.is_some() || auto.0.is_some() || keys.just_pressed(KeyCode::F9)
}

pub fn gputrace(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    auto: Res<AutoTrace>,
    streaming: Streaming,
    mut settled: Local<u32>,
    mut left: ResMut<CaptureFrames>,
    mut removal: ResMut<TraceRemoval>,
) {
    if let Some(pending) = removal.0.as_mut() {
        if check_ready(&mut pending.task).is_none() {
            return;
        }
        if let Some(pending) = removal.0.take() {
            match start(&pending.path) {
                Ok(()) => left.0 = FRAMES,
                Err(error) => error!("cannot capture {}: {error}", pending.path.display()),
            }
        }
        return;
    }
    if left.0 > 0 {
        left.0 -= 1;
        if left.0 == 0 {
            // SAFETY: the shared capture manager is a process-wide singleton that Metal creates on first use.
            unsafe { MTLCaptureManager::sharedCaptureManager() }.stopCapture();
            info!("gpu trace written");
            if auto.0.is_some() {
                commands.write_message(AppExit::Success);
            }
        }
        return;
    }
    if auto.0.is_some() && streaming.done() {
        *settled += 1;
    }
    let path = match (&auto.0, keys.just_pressed(KeyCode::F9)) {
        (Some(path), _) if *settled == 30 => path.as_str(),
        (_, true) => "mcrs.gputrace",
        _ => return,
    };
    match std::path::absolute(path) {
        Ok(path) => {
            let doomed = path.clone();
            let task = IoTaskPool::get().spawn(async move {
                match std::fs::remove_dir_all(&doomed) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => error!("cannot remove {}: {error}", doomed.display()),
                }
            });
            removal.0 = Some(Removal { path, task });
        }
        Err(error) => error!("cannot capture {path}: {error}"),
    }
}

enum CaptureError<Description> {
    Refused,
    NoDevice,
    Start(Description),
}

impl<Description: fmt::Display> fmt::Display for CaptureError<Description> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CaptureError::Refused => formatter
                .write_str("Metal refuses to write a trace; relaunch with MTL_CAPTURE_ENABLED=1"),
            CaptureError::NoDevice => formatter.write_str("this machine has no Metal device"),
            CaptureError::Start(description) => write!(formatter, "{description}"),
        }
    }
}

fn start(path: &Path) -> Result<(), CaptureError<impl fmt::Display>> {
    // SAFETY: the shared capture manager is a process-wide singleton that Metal creates on first use.
    let manager = unsafe { MTLCaptureManager::sharedCaptureManager() };
    if !manager.supportsDestination(MTLCaptureDestination::GPUTraceDocument) {
        return Err(CaptureError::Refused);
    }
    let device = MTLCreateSystemDefaultDevice().ok_or(CaptureError::NoDevice)?;
    let descriptor = MTLCaptureDescriptor::new();
    descriptor.set_capture_device(&device);
    descriptor.setDestination(MTLCaptureDestination::GPUTraceDocument);
    descriptor.setOutputURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(
        &path.to_string_lossy(),
    ))));
    manager
        .startCaptureWithDescriptor_error(&descriptor)
        .map_err(|error| CaptureError::Start(error.localizedDescription()))
}
