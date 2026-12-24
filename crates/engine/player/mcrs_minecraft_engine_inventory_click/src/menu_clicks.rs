use core::ops::Range;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::Local;
use bevy_ecs::system::ParamSet;
use bevy_ecs::system::Query;
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::World;
use mcrs_minecraft_container_click::Click;
use mcrs_minecraft_engine_inventory_menu::MenuButtons;
use mcrs_minecraft_engine_inventory_menu::MenuParts;
use mcrs_minecraft_engine_inventory_menu::Menus;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_item_request::Request;
use mcrs_minecraft_engine_item_request::RequestId;
use mcrs_minecraft_engine_slot_gate::SlotPolicy;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_click::Operations;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_inventory_transaction::Op;

use crate::MenuClickError;
use crate::MenuClicker;
use crate::MenuDrag;
use crate::click_menu::ClickMenu;
use crate::click_slots::ClickSlots;
use crate::click_slots::StackHandle;

#[derive(SystemParam)]
pub struct MenuClicks<'w, 's> {
    world_and_drags: ParamSet<'w, 's, (&'w World, Query<'w, 's, &'static mut MenuDrag>)>,
    viewers: Query<'w, 's, &'static Menus, With<Slots>>,
    menus: Query<
        'w,
        's,
        (
            &'static MenuLayout,
            &'static MenuParts,
            &'static MenuButtons,
        ),
    >,
    holders: Query<'w, 's, (&'static Slots, Option<&'static SlotPolicy>)>,
    stacks: Stacks<'w, 's>,
    ops: Local<'s, Operations<SlotRef, StackHandle>>,
}

impl MenuClicks<'_, '_> {
    pub fn plan(
        &mut self,
        viewer: Entity,
        click: Click,
        clicker: MenuClicker,
        shown: Option<Range<u16>>,
    ) -> Result<Request, MenuClickError> {
        let menu = (self.viewers.get(viewer).ok())
            .and_then(Menus::open)
            .ok_or(MenuClickError::NoOpenMenu)?;
        let (layout, parts, buttons) = self
            .menus
            .get(menu)
            .map_err(|_| MenuClickError::NoOpenMenu)?;
        let MenuDrag(mut drag) = *self
            .world_and_drags
            .p1()
            .get(menu)
            .map_err(|_| MenuClickError::NoMenuDrag)?;
        let slots = ClickSlots::read(
            self.world_and_drags.p0(),
            viewer,
            layout,
            parts,
            clicker.cursor,
            &self.holders,
            &mut self.stacks,
        );
        let click_menu = ClickMenu {
            layout,
            parts,
            buttons: *buttons,
            shown,
            slots: &slots,
        };
        let planned = mcrs_minecraft_inventory_click::request(
            click,
            clicker.player,
            &click_menu,
            &slots,
            &mut drag,
            &mut self.ops,
        );
        if let Ok(mut current) = self.world_and_drags.p1().get_mut(menu) {
            current.set_if_neq(MenuDrag(drag));
        }
        planned?;
        Ok(request(clicker.request, &self.ops))
    }

    pub fn cancel_drag(&mut self, menu: Entity) -> bool {
        let mut drags = self.world_and_drags.p1();
        let Ok(mut drag) = drags.get_mut(menu) else {
            return false;
        };
        drag.set_if_neq(MenuDrag::default())
    }
}

fn request(id: RequestId, ops: &Operations<SlotRef, StackHandle>) -> Request {
    let mut request = Request::new(id);
    for op in ops.iter() {
        request = match op {
            Op::Split { from, to, count } => request.with(Op::Split { from, to, count }),
            Op::Merge { from, to } => request.with(Op::Merge { from, to }),
            Op::Swap { left, right } => request.with(Op::Swap { left, right }),
            Op::Set { slot, stack, count } => request.with(Op::Set {
                slot,
                stack: stack.map(|stack| stack.stack.entity),
                count,
            }),
            Op::Drop { from, count } => request.with(Op::Drop { from, count }),
        };
    }
    request
}
