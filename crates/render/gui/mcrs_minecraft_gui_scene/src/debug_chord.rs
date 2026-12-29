use bevy::ecs::system::SystemParam;
use bevy::input::InputSystems;
use bevy::input::keyboard::{KeyboardFocusLost, KeyboardInput};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

pub const DEBUG_MODIFIER: KeyCode = KeyCode::F3;

#[derive(Resource, Default, Deref, DerefMut)]
pub struct DebugOverlay(pub bool);

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct DebugModifier {
    down: bool,
    used: bool,
}

impl DebugModifier {
    pub fn take_used(&mut self) -> bool {
        std::mem::take(&mut self.used)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ChordKey {
    key: KeyCode,
    suppressed: bool,
}

#[derive(Resource, Default)]
pub struct DebugChordKeys(Vec<ChordKey>);

impl DebugChordKeys {
    pub fn register(&mut self, key: KeyCode) {
        if !self.0.iter().any(|chord| chord.key == key) {
            self.0.push(ChordKey {
                key,
                suppressed: false,
            });
        }
    }

    pub fn is_suppressed(&self, key: KeyCode) -> bool {
        self.0
            .iter()
            .any(|chord| chord.key == key && chord.suppressed)
    }

    fn set_suppressed(&mut self, key: KeyCode, suppressed: bool) {
        for chord in self.0.iter_mut().filter(|chord| chord.key == key) {
            chord.suppressed = suppressed;
        }
    }

    fn clear_suppressed(&mut self) {
        for chord in &mut self.0 {
            chord.suppressed = false;
        }
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugChordPressed(pub KeyCode);

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DebugChordSystems {
    Track,
    Handle,
    Toggle,
}

pub struct DebugChordPlugin;

impl Plugin for DebugChordPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebugModifier>()
            .init_resource::<DebugChordKeys>()
            .add_message::<DebugChordPressed>()
            .configure_sets(PreUpdate, DebugChordSystems::Track.after(InputSystems))
            .configure_sets(
                Update,
                (DebugChordSystems::Handle, DebugChordSystems::Toggle).chain(),
            )
            .add_systems(
                PreUpdate,
                track_debug_chords
                    .run_if(keyboard_changed)
                    .in_set(DebugChordSystems::Track),
            );
    }
}

fn keyboard_changed(
    mut keys: MessageReader<KeyboardInput>,
    mut lost: MessageReader<KeyboardFocusLost>,
) -> bool {
    let keys = keys.read().count() > 0;
    let lost = lost.read().count() > 0;
    keys || lost
}

fn track_debug_chords(
    mut keys: MessageReader<KeyboardInput>,
    mut lost: MessageReader<KeyboardFocusLost>,
    cursor: Option<Single<&CursorOptions, With<PrimaryWindow>>>,
    mut chord_keys: ResMut<DebugChordKeys>,
    mut modifier: ResMut<DebugModifier>,
    mut chords: MessageWriter<DebugChordPressed>,
) {
    let grabbed = cursor.is_some_and(|cursor| cursor.grab_mode != CursorGrabMode::None);
    let mut next = *modifier;
    for event in keys.read().filter(|event| !event.repeat) {
        if event.key_code == DEBUG_MODIFIER {
            next.down = event.state.is_pressed();
        } else if !event.state.is_pressed() {
            chord_keys.set_suppressed(event.key_code, false);
        } else if next.down {
            chords.write(DebugChordPressed(event.key_code));
            if grabbed {
                chord_keys.set_suppressed(event.key_code, true);
            }
        }
    }
    if lost.read().count() > 0 {
        next.down = false;
        chord_keys.clear_suppressed();
    }
    modifier.set_if_neq(next);
}

#[derive(SystemParam)]
pub struct DebugChord<'w, 's> {
    modifier: ResMut<'w, DebugModifier>,
    chords: MessageReader<'w, 's, DebugChordPressed>,
}

impl DebugChord<'_, '_> {
    pub fn claim(&mut self) -> bool {
        let down = self.modifier.down;
        if down {
            self.mark_used();
        }
        down
    }

    pub fn presses(&mut self, key: KeyCode) -> usize {
        let presses = self.chords.read().filter(|chord| chord.0 == key).count();
        if presses > 0 {
            self.mark_used();
        }
        presses
    }

    fn mark_used(&mut self) {
        self.modifier
            .reborrow()
            .map_unchanged(|modifier| &mut modifier.used)
            .set_if_neq(true);
    }
}
