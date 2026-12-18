use bevy::prelude::*;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_gui_container::item_key_codes;
use mcrs_minecraft_gui_options::code_from_bind_key;
use mcrs_minecraft_inventory_input::HandInput;
use mcrs_minecraft_player_holders::HandAction;

use crate::input;

pub struct HandKeysPlugin;

impl Plugin for HandKeysPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            RunFixedMainLoop,
            read_hand_keys
                .run_if(input::cursor_grabbed_without_screen)
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        );
    }
}

fn read_hand_keys(
    keys: Res<ButtonInput<KeyCode>>,
    options: Option<Res<ClientOptions>>,
    player: Single<Entity, With<Player>>,
    mut inputs: MessageWriter<HandInput>,
) {
    let drop_key = options.as_deref().map_or(Some(item_key_codes::DROP), |o| {
        code_from_bind_key(o.key_binds.drop)
    });
    let swap_key = options
        .as_deref()
        .map_or(Some(item_key_codes::SWAP_OFFHAND), |o| {
            code_from_bind_key(o.key_binds.swap_hands)
        });
    let drop = if keys.any_pressed(item_key_codes::CONTROL) {
        HandAction::DropStack
    } else {
        HandAction::DropOne
    };
    for (key, action) in [(drop_key, drop), (swap_key, HandAction::SwapHands)] {
        if let Some(key) = key
            && keys.just_pressed(key)
        {
            inputs.write(HandInput {
                viewer: *player,
                action,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
    use mcrs_minecraft_client_options::BindKey;
    use mcrs_minecraft_gui_screen::ScreenStack;

    #[test]
    fn drop_and_swap_hands_follow_rebound_client_options() {
        let mut app = App::new();
        let mut options = ClientOptions::default();
        options.key_binds.drop = BindKey::KeyG;
        options.key_binds.swap_hands = BindKey::KeyH;
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ScreenStack>()
            .insert_resource(options)
            .add_message::<HandInput>()
            .add_systems(Update, read_hand_keys);
        app.world_mut().spawn((
            PrimaryWindow,
            CursorOptions {
                grab_mode: CursorGrabMode::Locked,
                ..default()
            },
        ));
        let player = app.world_mut().spawn(Player).id();

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyQ);
        app.update();
        let drained: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<HandInput>>()
            .drain()
            .collect();
        assert!(drained.is_empty());

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyG);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyH);
        app.update();
        let drained: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<HandInput>>()
            .drain()
            .collect();
        assert_eq!(
            drained,
            vec![
                HandInput {
                    viewer: player,
                    action: HandAction::DropOne,
                },
                HandInput {
                    viewer: player,
                    action: HandAction::SwapHands,
                },
            ]
        );
    }
}
