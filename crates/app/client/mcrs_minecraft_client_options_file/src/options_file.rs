use std::io;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::tasks::futures;
use bevy::tasks::{IoTaskPool, Task, block_on};
use mcrs_atomic_file::write_atomic;
use mcrs_minecraft_client_options::ClientOptions;

#[derive(Resource)]
struct OptionsFile {
    path: PathBuf,
    write: Option<Task<io::Result<()>>>,
    stored: ClientOptions,
    seen: ClientOptions,
    owed: bool,
    failed: bool,
}

pub struct OptionsFilePlugin {
    pub path: PathBuf,
    pub stored: ClientOptions,
}

impl Plugin for OptionsFilePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(OptionsFile {
            path: self.path.clone(),
            write: None,
            stored: self.stored,
            seen: self.stored,
            owed: false,
            failed: false,
        })
        .add_systems(
            Last,
            (
                take_changes.run_if(resource_changed::<ClientOptions>),
                collect_write.run_if(|file: Res<OptionsFile>| file.write.is_some()),
                save_options.run_if(save_pending),
                save_options_at_exit.run_if(on_message::<AppExit>),
            )
                .chain(),
        );
    }
}

fn take_changes(options: Res<ClientOptions>, mut file: ResMut<OptionsFile>) {
    let file = file.bypass_change_detection();
    if !options.is_added() && file.stored.take_changes(&file.seen, &options) {
        file.owed = true;
    }
    file.seen = *options;
}

fn collect_write(mut file: ResMut<OptionsFile>) {
    let file = file.bypass_change_detection();
    if let Some(write) = &mut file.write
        && let Some(saved) = futures::check_ready(write)
    {
        file.failed = saved.is_err();
        file.write = None;
    }
}

fn save_pending(file: Res<OptionsFile>, buttons: Option<Res<ButtonInput<MouseButton>>>) -> bool {
    file.owed
        && file.write.is_none()
        && !buttons.is_some_and(|buttons| buttons.pressed(MouseButton::Left))
}

fn save_options(mut file: ResMut<OptionsFile>) {
    let file = file.bypass_change_detection();
    file.owed = false;
    let Some(text) = options_text(&file.stored) else {
        return;
    };
    let path = file.path.clone();
    file.write = Some(IoTaskPool::get().spawn(async move { write_options(&path, &text) }));
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::blocking_in_system,
        reason = "the app exits after this frame, so the options must reach the disk before the process ends"
    )
)]
fn save_options_at_exit(mut file: ResMut<OptionsFile>) {
    let file = file.bypass_change_detection();
    if let Some(write) = file.write.take() {
        file.failed = block_on(write).is_err();
    }
    if (file.owed || file.failed)
        && let Some(text) = options_text(&file.stored)
    {
        file.owed = false;
        file.failed = write_options(&file.path, &text).is_err();
    }
}

fn options_text(options: &ClientOptions) -> Option<String> {
    serde_json::to_string_pretty(options)
        .inspect_err(|error| warn!("the client options do not serialize: {error}"))
        .ok()
}

fn write_options(path: &Path, text: &str) -> io::Result<()> {
    write_atomic(path, text.as_bytes()).inspect_err(|error| {
        warn!(
            "the client options cannot be saved to {}: {error}",
            path.display()
        );
    })
}

#[cfg(test)]
mod tests {
    use bevy::app::TaskPoolPlugin;
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn a_change_after_start_up_saves_the_options_once() {
        let path = std::env::temp_dir().join(format!("mcrs-options-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut app = App::new();
        app.insert_resource(ClientOptions::default()).add_plugins((
            TaskPoolPlugin::default(),
            OptionsFilePlugin {
                path: path.clone(),
                stored: ClientOptions::default(),
            },
        ));
        app.update();
        app.update();
        assert!(!path.exists(), "the start-up options are not saved");

        app.world_mut()
            .resource_mut::<ClientOptions>()
            .map_unchanged(|options| &mut options.fov)
            .set_if_neq(90);
        app.update();
        while app.world().resource::<OptionsFile>().write.is_some() {
            app.update();
        }
        let saved: ClientOptions =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved, *app.world().resource::<ClientOptions>());

        std::fs::remove_file(&path).unwrap();
        app.update();
        app.update();
        assert!(!path.exists(), "one change is saved once");
    }

    #[test]
    fn a_change_under_the_held_left_button_waits_and_the_exit_saves_it() {
        let path =
            std::env::temp_dir().join(format!("mcrs-options-held-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut app = App::new();
        app.insert_resource(ClientOptions::default())
            .add_plugins((
                TaskPoolPlugin::default(),
                OptionsFilePlugin {
                    path: path.clone(),
                    stored: ClientOptions::default(),
                },
            ))
            .init_resource::<ButtonInput<MouseButton>>();
        app.update();

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.world_mut()
            .resource_mut::<ClientOptions>()
            .map_unchanged(|options| &mut options.fov)
            .set_if_neq(90);
        app.update();
        assert!(!path.exists(), "a drag is saved after its release");

        app.world_mut().write_message(AppExit::Success);
        app.update();
        let saved: ClientOptions =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved.fov, 90);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn an_in_flight_write_that_failed_is_retried_at_exit() {
        let path =
            std::env::temp_dir().join(format!("mcrs-options-inflight-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut app = App::new();
        app.insert_resource(ClientOptions::default())
            .add_plugins((
                TaskPoolPlugin::default(),
                OptionsFilePlugin {
                    path: path.clone(),
                    stored: ClientOptions::default(),
                },
            ))
            .init_resource::<ButtonInput<MouseButton>>();
        app.update();
        app.world_mut().resource_mut::<OptionsFile>().write =
            Some(IoTaskPool::get().spawn(async { Err(io::Error::other("the disk is full")) }));

        app.world_mut()
            .run_system_once(save_options_at_exit)
            .unwrap();
        assert!(
            path.exists(),
            "the exit writes again after the failed write"
        );
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_save_that_failed_is_tried_again_only_when_the_client_stops() {
        let folder =
            std::env::temp_dir().join(format!("mcrs-options-retry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::write(&folder, "").unwrap();
        let path = folder.join("options.json");
        let mut app = App::new();
        app.insert_resource(ClientOptions::default())
            .add_plugins((
                TaskPoolPlugin::default(),
                OptionsFilePlugin {
                    path: path.clone(),
                    stored: ClientOptions::default(),
                },
            ))
            .init_resource::<ButtonInput<MouseButton>>();
        app.update();

        app.world_mut()
            .resource_mut::<ClientOptions>()
            .map_unchanged(|options| &mut options.fov)
            .set_if_neq(90);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        while app.world().resource::<OptionsFile>().write.is_some() {
            app.update();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        std::fs::remove_file(&folder).unwrap();
        app.update();
        app.update();
        assert!(!path.exists(), "a later frame does not try the save again");

        app.world_mut().write_message(AppExit::Success);
        app.update();
        let saved: ClientOptions =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved.fov, 90);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn saved_after(
        app: &mut App,
        path: &Path,
        edit: impl FnOnce(&mut ClientOptions),
    ) -> ClientOptions {
        edit(&mut app.world_mut().resource_mut::<ClientOptions>());
        app.update();
        while app.world().resource::<OptionsFile>().write.is_some() {
            app.update();
        }
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn an_override_stays_out_of_the_file_until_the_session_changes_its_field() {
        type Edit = fn(&mut ClientOptions);
        let cases: [(&str, Edit, Edit, Edit); 3] = [
            (
                "view_distance",
                |options| options.view_distance = Some(8),
                |options| options.view_distance = Some(16),
                |options| options.view_distance = Some(20),
            ),
            (
                "vsync",
                |options| options.vsync = false,
                |options| options.vsync = true,
                |options| options.vsync = false,
            ),
            (
                "fullscreen",
                |options| options.fullscreen = true,
                |options| options.fullscreen = false,
                |options| options.fullscreen = true,
            ),
        ];
        for (index, (field, file_value, override_value, other_value)) in
            cases.into_iter().enumerate()
        {
            let path = std::env::temp_dir().join(format!(
                "mcrs-options-override-{index}-{}.json",
                std::process::id()
            ));
            let _ = std::fs::remove_file(&path);
            let mut stored = ClientOptions::default();
            file_value(&mut stored);
            let mut start = stored;
            override_value(&mut start);
            let mut app = App::new();
            app.insert_resource(start).add_plugins((
                TaskPoolPlugin::default(),
                OptionsFilePlugin {
                    path: path.clone(),
                    stored,
                },
            ));
            app.update();

            let mut expected = stored;
            expected.fov = 90;
            let saved = saved_after(&mut app, &path, |options| options.fov = 90);
            assert_eq!(saved, expected, "{field}: the file keeps its value");

            saved_after(&mut app, &path, other_value);
            let saved = saved_after(&mut app, &path, override_value);
            override_value(&mut expected);
            assert_eq!(saved, expected, "{field}: a session choice is saved");
            std::fs::remove_file(&path).unwrap();
        }
    }
}
