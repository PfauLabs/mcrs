use bevy::ecs::system::{StaticSystemParam, SystemParam, SystemParamItem};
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

#[derive(SystemParam)]
pub struct Redrawn<'w, 's, C: Component> {
    changed: Query<'w, 's, (), Changed<C>>,
    removed: RemovedComponents<'w, 's, C>,
}

impl<C: Component> Redrawn<'_, '_, C> {
    fn any(&mut self) -> bool {
        !self.changed.is_empty() || !self.removed.is_empty()
    }
}

pub trait RedrawInputs {
    type Param: SystemParam + 'static;

    fn any(param: &mut SystemParamItem<Self::Param>) -> bool;
}

macro_rules! redraw_inputs {
    ($($ty:ident $index:tt),+) => {
        impl<$($ty: Component),+> RedrawInputs for ($($ty,)+) {
            type Param = ($(Redrawn<'static, 'static, $ty>,)+);

            fn any(param: &mut SystemParamItem<Self::Param>) -> bool {
                false $(|| param.$index.any())+
            }
        }
    };
}

redraw_inputs!(A 0);
redraw_inputs!(A 0, B 1);
redraw_inputs!(A 0, B 1, C 2);
redraw_inputs!(A 0, B 1, C 2, D 3);
redraw_inputs!(A 0, B 1, C 2, D 3, E 4);
redraw_inputs!(A 0, B 1, C 2, D 3, E 4, F 5);
redraw_inputs!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
redraw_inputs!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub fn redraws_on<Inputs: RedrawInputs>(mut param: StaticSystemParam<Inputs::Param>) -> bool {
    Inputs::any(&mut param)
}
