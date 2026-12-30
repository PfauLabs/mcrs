use bevy_app::{App, AppExit};

pub fn refuse_start(app: &mut App, plugin: &str, missing: &str) {
    tracing::error!(
        "the server does not start: {plugin} needs {missing}; add {missing} before it, or leave out {plugin}"
    );
    app.world_mut().write_message(AppExit::error());
}
