use bevy::input::common_conditions::input_just_released;
use bevy::prelude::*;
use mcrs_minecraft_client_chat::{ClearChat, DebugFeedback};
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_gui_scene::{
    DEBUG_MODIFIER, DebugChord, DebugChordKeys, DebugChordPlugin, DebugChordPressed,
    DebugChordSystems, DebugModifier, DebugOverlay,
};

const RELOAD_CHUNKS: KeyCode = KeyCode::KeyA;
const CLEAR_CHAT: KeyCode = KeyCode::KeyD;
const ADVANCED_TOOLTIPS: KeyCode = KeyCode::KeyH;
const PAUSE_ON_LOST_FOCUS: KeyCode = KeyCode::KeyP;

#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReloadChunks;

pub struct DebugOverlayPlugin;

impl Plugin for DebugOverlayPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<DebugChordPlugin>() {
            app.add_plugins(DebugChordPlugin);
        }
        let mut keys = app.world_mut().get_resource_or_init::<DebugChordKeys>();
        for key in [
            RELOAD_CHUNKS,
            CLEAR_CHAT,
            ADVANCED_TOOLTIPS,
            PAUSE_ON_LOST_FOCUS,
        ] {
            keys.register(key);
        }
        app.init_resource::<DebugOverlay>()
            .add_message::<DebugFeedback>()
            .add_message::<ClearChat>()
            .add_message::<ReloadChunks>()
            .configure_sets(
                Update,
                DebugChordSystems::Handle.before(mcrs_minecraft_client_chat::ChatLogSystems),
            )
            .add_systems(
                Update,
                (
                    reload_chunks_chord
                        .run_if(on_message::<DebugChordPressed>)
                        .in_set(DebugChordSystems::Handle),
                    clear_chat_chord
                        .run_if(on_message::<DebugChordPressed>)
                        .in_set(DebugChordSystems::Handle),
                    toggle_advanced_tooltips
                        .run_if(
                            on_message::<DebugChordPressed>
                                .and_then(resource_exists::<ClientOptions>),
                        )
                        .in_set(DebugChordSystems::Handle),
                    toggle_pause_on_lost_focus
                        .run_if(
                            on_message::<DebugChordPressed>
                                .and_then(resource_exists::<ClientOptions>),
                        )
                        .in_set(DebugChordSystems::Handle),
                    toggle_overlay
                        .run_if(input_just_released(DEBUG_MODIFIER))
                        .in_set(DebugChordSystems::Toggle),
                ),
            );
    }
}

fn toggle_overlay(mut modifier: ResMut<DebugModifier>, mut overlay: ResMut<DebugOverlay>) {
    if !modifier.take_used() {
        **overlay = !**overlay;
    }
}

fn reload_chunks_chord(
    mut chord: DebugChord,
    mut reload: MessageWriter<ReloadChunks>,
    mut feedback: MessageWriter<DebugFeedback>,
) {
    for _ in 0..chord.presses(RELOAD_CHUNKS) {
        reload.write(ReloadChunks);
        feedback.write(DebugFeedback("debug.reload_chunks.message"));
    }
}

fn clear_chat_chord(mut chord: DebugChord, mut clears: MessageWriter<ClearChat>) {
    if chord.presses(CLEAR_CHAT) > 0 {
        clears.write(ClearChat);
    }
}

fn toggle_advanced_tooltips(
    mut chord: DebugChord,
    mut options: ResMut<ClientOptions>,
    mut feedback: MessageWriter<DebugFeedback>,
) {
    for _ in 0..chord.presses(ADVANCED_TOOLTIPS) {
        options.advanced_tooltips = !options.advanced_tooltips;
        feedback.write(DebugFeedback(if options.advanced_tooltips {
            "debug.advanced_tooltips.on"
        } else {
            "debug.advanced_tooltips.off"
        }));
    }
}

fn toggle_pause_on_lost_focus(
    mut chord: DebugChord,
    mut options: ResMut<ClientOptions>,
    mut feedback: MessageWriter<DebugFeedback>,
) {
    for _ in 0..chord.presses(PAUSE_ON_LOST_FOCUS) {
        options.pause_on_lost_focus = !options.pause_on_lost_focus;
        feedback.write(DebugFeedback(if options.pause_on_lost_focus {
            "debug.pause_focus.on"
        } else {
            "debug.pause_focus.off"
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::InputPlugin;
    use bevy::input::keyboard::Key;
    use mcrs_minecraft_gui_fixtures::gui_test_app::{drained, hold, release};

    fn key_app() -> App {
        let mut app = App::new();
        app.add_plugins((InputPlugin, DebugOverlayPlugin))
            .init_resource::<ClientOptions>();
        app
    }

    fn advanced_tooltips(app: &App) -> bool {
        app.world().resource::<ClientOptions>().advanced_tooltips
    }

    #[test]
    fn f3_h_toggles_advanced_tooltips_and_suppresses_overlay() {
        let mut app = key_app();
        let h = Key::Character("h".into());
        for (on, key) in [
            (true, "debug.advanced_tooltips.on"),
            (false, "debug.advanced_tooltips.off"),
        ] {
            hold(&mut app, DEBUG_MODIFIER, Key::F3);
            hold(&mut app, ADVANCED_TOOLTIPS, h.clone());
            assert_eq!(advanced_tooltips(&app), on);
            assert_eq!(drained::<DebugFeedback>(&mut app), vec![DebugFeedback(key)]);
            release(&mut app, ADVANCED_TOOLTIPS, h.clone());
            release(&mut app, DEBUG_MODIFIER, Key::F3);
            assert!(!**app.world().resource::<DebugOverlay>());
        }
    }

    #[test]
    fn bare_h_leaves_advanced_tooltips_unchanged() {
        let mut app = key_app();
        hold(&mut app, ADVANCED_TOOLTIPS, Key::Character("h".into()));
        assert!(!advanced_tooltips(&app));
        assert!(!app.world_mut().resource_mut::<DebugModifier>().take_used());
        assert!(drained::<DebugFeedback>(&mut app).is_empty());
    }
}
