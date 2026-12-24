use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Commands;
use bevy_ecs::world::World;
use mcrs_minecraft_inventory_input::MenuAction;
use mcrs_minecraft_inventory_input::MenuInput;

use crate::close_menu::close_menu;
use crate::predict_click::predict_click;
use crate::predict_creative::load_creative_hotbar;
use crate::predict_creative::predict_creative;

pub(crate) fn apply_menu_inputs(mut inputs: MessageReader<MenuInput>, mut commands: Commands) {
    for input in inputs.read() {
        let viewer = input.viewer;
        match &input.action {
            &MenuAction::Click(click) => {
                commands.queue(move |world: &mut World| predict_click(world, viewer, click));
            }
            MenuAction::Creative(creative) => {
                let creative = creative.clone();
                commands.queue(move |world: &mut World| predict_creative(world, viewer, creative));
            }
            MenuAction::LoadCreativeHotbar(slots) => {
                let slots = *slots.clone();
                commands.queue(move |world: &mut World| load_creative_hotbar(world, viewer, slots));
            }
            MenuAction::Close => {
                commands.queue(move |world: &mut World| {
                    if let Err(error) = world.run_system_cached_with(close_menu, viewer) {
                        tracing::warn!(%error, "the client closes no predicted menu");
                    }
                });
            }
            _ => {}
        }
    }
}
