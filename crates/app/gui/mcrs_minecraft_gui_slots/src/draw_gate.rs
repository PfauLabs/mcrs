use bevy::prelude::*;
use mcrs_minecraft_engine_inventory_menu::{MenuParts, MenuTitle, Menus};
use mcrs_minecraft_engine_slots::{SlotChanged, Slots};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_stack::{Count, Kind, Patch};
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::shown_drag_preview::ShownDragPreview;
use mcrs_minecraft_font::ClientLanguage;
use mcrs_minecraft_gui_item_icon::ItemIcons;
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiPointer;

type HolderChanged = Or<(
    Changed<PlayerHolders>,
    Changed<Menus>,
    Changed<Abilities>,
    Changed<AttributeInstances>,
    Changed<Slots>,
)>;

type MenuChanged = Or<(Changed<MenuLayout>, Changed<MenuParts>, Changed<MenuTitle>)>;

type StackChanged = Or<(
    Changed<SlotIcon>,
    Changed<Kind>,
    Changed<Count>,
    Changed<Patch>,
)>;

pub fn slot_view_changed() -> impl SystemCondition<()> {
    resource_changed::<GuiPointer>
        .or_else(resource_changed::<GuiConfig>)
        .or_else(resource_changed_or_removed::<ShownDragPreview>)
        .or_else(resource_exists_and_changed::<ClientLanguage>)
        .or_else(any_match_filter::<HolderChanged>)
        .or_else(any_match_filter::<MenuChanged>)
        .or_else(any_match_filter::<StackChanged>)
        .or_else(any_component_removed::<Menus>)
        .or_else(any_component_removed::<PlayerHolders>)
        .or_else(any_component_removed::<Abilities>)
        .or_else(any_component_removed::<AttributeInstances>)
        .or_else(on_message::<SlotChanged>)
        .or_else(ItemIcons::changed())
}

fn changed_or_removed<C: Component>() -> impl SystemCondition<()> {
    any_match_filter::<Changed<C>>.or_else(any_component_removed::<C>)
}

pub trait RedrawInputs {
    fn changed_or_removed() -> impl SystemCondition<()>;
}

macro_rules! redraw_inputs {
    ($first:ident $(, $rest:ident)*) => {
        impl<$first: Component $(, $rest: Component)*> RedrawInputs for ($first, $($rest,)*) {
            fn changed_or_removed() -> impl SystemCondition<()> {
                changed_or_removed::<$first>()$(.or_else(changed_or_removed::<$rest>()))*
            }
        }
    };
}

redraw_inputs!(A);
redraw_inputs!(A, B);
redraw_inputs!(A, B, C);
redraw_inputs!(A, B, C, D);
redraw_inputs!(A, B, C, D, E);
redraw_inputs!(A, B, C, D, E, F);
redraw_inputs!(A, B, C, D, E, F, G);
redraw_inputs!(A, B, C, D, E, F, G, H);

pub fn redraws_on<Inputs: RedrawInputs>() -> impl SystemCondition<()> {
    Inputs::changed_or_removed()
}
