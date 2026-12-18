use core::mem;
use core::time::Duration;
use mcrs_minecraft_gui_menu::{CursorGrab, grab, modifiers};
use std::collections::VecDeque;

use bevy::ecs::system::SystemParam;
use bevy::input::ButtonState;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_container_click::{Clicked, Gesture};
use mcrs_minecraft_container_gesture::{
    DragPreview, GestureClick, GestureFrame, MenuGesture, Modifiers, PointerMotion,
};
use mcrs_minecraft_engine_inventory_click::{MenuTargetView, MenuTargets};
use mcrs_minecraft_engine_inventory_menu::{MenuParts, Menus};
use mcrs_minecraft_engine_slots::{SlotRef, Slots};
use mcrs_minecraft_game_mode::Abilities;
use mcrs_minecraft_inventory_input::{MenuAction, MenuInput};
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_menu_geometry::MenuGeometry;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_widget_kernel::KeyModifiers;

use crate::gesture_input::{self, GestureInput, MenuStacksView};
use crate::hover::GridStacks;
use crate::hover::Hover;
use crate::item_key_codes;
use crate::menu_screen;
use crate::menu_screen_kind::{MenuScreenKind, MenuScreens};
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_slots::MenuStacks;
use mcrs_minecraft_gui_slots::ShownDragPreview;

pub const INVENTORY: KeyCode = KeyCode::KeyE;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerKeyBinds {
    pub inventory: Option<KeyCode>,
    pub drop: Option<KeyCode>,
    pub swap_hands: Option<KeyCode>,
    pub chat: Option<KeyCode>,
}

impl Default for ContainerKeyBinds {
    fn default() -> Self {
        Self {
            inventory: Some(INVENTORY),
            drop: Some(item_key_codes::DROP),
            swap_hands: Some(item_key_codes::SWAP_OFFHAND),
            chat: Some(KeyCode::KeyT),
        }
    }
}

const NOTCHES_PER_LOGICAL_PIXEL: f64 = 0.1;

#[derive(Clone, Copy, Debug)]
pub enum ScreenEvent {
    Press(MouseButton),
    Release(MouseButton),
    Key(Gesture),
    Close,
}

pub trait ScreenInput: From<ScreenEvent> {
    type Part: Copy + core::fmt::Debug;

    fn closes(&self) -> bool;
}

impl ScreenInput for ScreenEvent {
    type Part = ();

    fn closes(&self) -> bool {
        matches!(self, Self::Close)
    }
}

#[derive(Clone, Debug)]
struct QueuedEvent<E: ScreenInput> {
    event: E,
    hover: Hover<E::Part>,
    modifiers: Modifiers,
    at: Duration,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PendingInput {
    #[default]
    Stale,
    Live,
}

pub struct ClickState<E: ScreenInput> {
    pointer: Option<DVec2>,
    events: VecDeque<QueuedEvent<E>>,
    sent: Vec<MenuInput>,
    clicks: Vec<GestureClick>,
    preview: DragPreview,
    gesture: MenuGesture<ItemStack>,
}

impl<E: ScreenInput> Default for ClickState<E> {
    fn default() -> Self {
        Self {
            pointer: None,
            events: VecDeque::new(),
            sent: Vec::new(),
            clicks: Vec::new(),
            preview: DragPreview::default(),
            gesture: MenuGesture::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum FrameEnd<X> {
    Open,
    Closed,
    Other(X),
}

#[derive(SystemParam)]
pub struct Gestures<'w, 's> {
    mouse: MessageReader<'w, 's, MouseButtonInput>,
    keyboard: MessageReader<'w, 's, KeyboardInput>,
    wheel: MessageReader<'w, 's, MouseWheel>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    time: Res<'w, Time<Real>>,
}

impl Gestures<'_, '_> {
    pub fn key_modifiers(&self) -> KeyModifiers {
        modifiers(&self.keys)
    }

    pub fn wheel_notches(&mut self, pointer: &ScreenPointer) -> f64 {
        self.wheel.read().map(|wheel| pointer.notches(wheel)).sum()
    }

    pub(crate) fn skip_wheel(&mut self) {
        self.wheel.clear();
    }
}

#[derive(SystemParam)]
pub struct ScreenPointer<'w, 's> {
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    size: Res<'w, GuiSize>,
    pointer: Res<'w, GuiPointer>,
}

impl ScreenPointer<'_, '_> {
    pub fn size(&self) -> GuiSize {
        *self.size
    }

    pub fn gui_pointer(&self) -> GuiPointer {
        *self.pointer
    }

    fn position(&self) -> DVec2 {
        self.pointer.at()
    }

    fn notches(&self, wheel: &MouseWheel) -> f64 {
        let scale = (self.window.single()).map_or(1.0, Window::scale_factor);
        f64::from(wheel.y) * notches_per_unit(wheel.unit, scale)
    }

    pub fn hover(&self, geometry: Option<MenuGeometry>) -> Hover {
        let size = *self.size;
        let pointer = self.pointer.point();
        let Some(geometry) = geometry else {
            return Hover::Menu(Clicked::Outside);
        };
        let corner = geometry.window(size.width, size.height);
        if geometry.is_inventory()
            && menu_screen::recipe_book_button(corner).contains_point(pointer)
        {
            Hover::RecipeBookButton
        } else {
            Hover::Menu(geometry.clicked_at(corner, pointer))
        }
    }
}

#[derive(SystemParam)]
pub struct LocalStacks<'w, 's> {
    player: Query<
        'w,
        's,
        (
            Entity,
            &'static PlayerHolders,
            &'static Menus,
            Option<&'static Abilities>,
        ),
        With<Player>,
    >,
    menus: Query<'w, 's, (&'static MenuLayout, &'static MenuParts)>,
    holders: Query<'w, 's, &'static Slots>,
    screens: MenuScreens<'w, 's>,
}

#[derive(Clone, Copy)]
pub struct OpenMenu<'a> {
    viewer: Entity,
    instant_build: bool,
    holders: &'a PlayerHolders,
    layout: &'a MenuLayout,
    parts: &'a MenuParts,
}

impl OpenMenu<'_> {
    pub fn geometry(self) -> Option<MenuGeometry> {
        MenuGeometry::of_layout(self.layout)
    }

    fn cursor(self) -> SlotRef {
        SlotRef {
            holder: self.holders.cursor,
            index: 0,
        }
    }

    pub fn read_targets<'t>(
        self,
        targets: Option<&'t mut MenuTargets>,
    ) -> Option<MenuTargetView<'t>> {
        targets?.read(self.viewer, self.cursor())
    }
}

impl LocalStacks<'_, '_> {
    fn player(&self) -> Option<Entity> {
        self.player.single().ok().map(|(entity, ..)| entity)
    }

    pub fn clicked(&self) -> Option<MenuScreenKind> {
        let (_, _, menus, _) = self.player.single().ok()?;
        self.screens.clicked(menus)
    }

    fn close_screens(&self, mut commands: Commands) {
        for screen in self.screens.iter() {
            MenuScreenKind::close(commands.entity(screen));
        }
    }

    pub fn open_menu(&self) -> Option<OpenMenu<'_>> {
        let (viewer, holders, menus, abilities) = self.player.single().ok()?;
        let menu = menus.open()?;
        let (layout, parts) = self.menus.get(menu).ok()?;
        Some(OpenMenu {
            viewer,
            instant_build: abilities.is_some_and(|abilities| abilities.instant_build),
            holders,
            layout,
            parts,
        })
    }

    pub fn collect_stacks(&self, open: OpenMenu, stacks: &mut MenuStacks) {
        stacks.collect(open.layout, open.parts, open.holders.cursor, |slot| {
            self.holders
                .get(slot.holder)
                .ok()?
                .get(usize::from(slot.index))
        });
    }
}

#[derive(SystemParam)]
pub struct ClickOutputs<'w, 's> {
    commands: Commands<'w, 's>,
    cursor: Query<'w, 's, &'static mut CursorOptions, With<PrimaryWindow>>,
    inputs: MessageWriter<'w, MenuInput>,
    drag_preview: ResMut<'w, ShownDragPreview>,
    input: ResMut<'w, PendingInput>,
}

pub fn key_event_with(key: KeyCode, binds: ContainerKeyBinds) -> Option<ScreenEvent> {
    if key == KeyCode::Escape || binds.inventory == Some(key) {
        return Some(ScreenEvent::Close);
    }
    item_key_codes::key_gesture_with(key, binds.drop, binds.swap_hands).map(ScreenEvent::Key)
}

pub fn key_event(key: KeyCode) -> Option<ScreenEvent> {
    key_event_with(key, ContainerKeyBinds::default())
}

impl<E: ScreenInput> ClickState<E> {
    pub fn reset(&mut self, gestures: &mut Gestures) {
        gestures.mouse.clear();
        gestures.keyboard.clear();
        gestures.wheel.clear();
        self.events.clear();
        self.pointer = None;
        self.gesture = MenuGesture::default();
    }

    pub fn restart_if_stale(
        &mut self,
        gestures: &mut Gestures,
        outputs: &mut ClickOutputs,
    ) -> bool {
        if *outputs.input == PendingInput::Live {
            return false;
        }
        self.restart(gestures, outputs);
        true
    }

    pub(crate) fn restart(&mut self, gestures: &mut Gestures, outputs: &mut ClickOutputs) {
        self.reset(gestures);
        outputs.drag_preview.set_if_neq(ShownDragPreview::default());
        outputs.input.set_if_neq(PendingInput::Live);
    }

    pub fn is_idle(&self, gestures: &Gestures) -> bool {
        gestures.mouse.is_empty()
            && gestures.keyboard.is_empty()
            && gestures.wheel.is_empty()
            && self.events.is_empty()
            && !self.gesture.is_dragging()
    }

    pub fn move_pointer(&mut self, pointer: &ScreenPointer) -> PointerMotion {
        let position = Some(pointer.position());
        if mem::replace(&mut self.pointer, position) == position {
            PointerMotion::Still
        } else {
            PointerMotion::Moved
        }
    }

    pub fn has_sent(&self) -> bool {
        !self.sent.is_empty()
    }

    pub fn collect(
        &mut self,
        gestures: &mut Gestures,
        hover: Hover<E::Part>,
        mut key: impl FnMut(&KeyboardInput) -> Option<E>,
    ) {
        let modifiers = Modifiers {
            shift: gestures.keys.any_pressed(item_key_codes::SHIFT),
            control: gestures.keys.any_pressed(item_key_codes::CONTROL),
        };
        let at = gestures.time.elapsed();
        for event in gestures.mouse.read() {
            if gesture_input::gesture_button(event.button).is_some() {
                let event = match event.state {
                    ButtonState::Pressed => ScreenEvent::Press(event.button),
                    ButtonState::Released => ScreenEvent::Release(event.button),
                };
                self.events.push_back(QueuedEvent {
                    event: event.into(),
                    hover,
                    modifiers,
                    at,
                });
            }
        }
        for event in gestures.keyboard.read() {
            if event.state != ButtonState::Pressed {
                continue;
            }
            let Some(event) = key(event) else {
                continue;
            };
            self.events.push_back(QueuedEvent {
                event,
                hover,
                modifiers,
                at,
            });
        }
    }

    pub fn run_frame<'a, 'w, 's, G: GridStacks, X>(
        &'a mut self,
        open: OpenMenu<'a>,
        menu: MenuStacksView<'a, 'w, 's>,
        input: impl FnOnce(
            GestureFrame<'a, MenuStacksView<'a, 'w, 's>>,
            Entity,
            &'a mut Vec<MenuInput>,
        ) -> GestureInput<'a, 'w, 's, G>,
        hover: Hover<E::Part>,
        motion: Option<PointerMotion>,
        mut play: impl FnMut(
            &mut GestureInput<'a, 'w, 's, G>,
            E,
            Hover<E::Part>,
            Modifiers,
            Duration,
        ) -> Option<FrameEnd<X>>,
    ) -> FrameEnd<X> {
        let frame = GestureFrame {
            viewer: menu.viewer(open.instant_build),
            gesture: &mut self.gesture,
            sent: &mut self.clicks,
        };
        let mut frame = input(frame, open.viewer, &mut self.sent);
        if let Some(motion) = motion {
            frame.follow_pointer(hover, motion, &mut self.preview);
        }
        let end = loop {
            let Some(queued) = self.events.pop_front() else {
                break FrameEnd::Open;
            };
            let sent = frame.sent.len();
            let QueuedEvent {
                event,
                hover,
                modifiers,
                at,
            } = queued;
            if let Some(end) = play(&mut frame, event, hover, modifiers, at) {
                if matches!(end, FrameEnd::Closed) {
                    self.events.clear();
                }
                break end;
            }
            if frame.sent.len() > sent {
                break FrameEnd::Open;
            }
        };
        frame.project_preview(&mut self.preview);
        end
    }

    pub fn drain_without_menu<X>(&mut self) -> FrameEnd<X> {
        self.gesture = MenuGesture::default();
        self.preview.clear();
        if (self.events.drain(..)).any(|queued| queued.event.closes()) {
            FrameEnd::Closed
        } else {
            FrameEnd::Open
        }
    }

    pub fn finish<X>(
        &mut self,
        end: FrameEnd<X>,
        stacks: &LocalStacks,
        outputs: &mut ClickOutputs,
    ) -> Option<X> {
        for input in self.sent.drain(..) {
            outputs.inputs.write(input);
        }
        let other = match end {
            FrameEnd::Open => None,
            FrameEnd::Other(other) => Some(other),
            FrameEnd::Closed => {
                self.preview.clear();
                if let Some(player) = stacks.player() {
                    outputs.inputs.write(MenuInput {
                        viewer: player,
                        action: MenuAction::Close,
                    });
                }
                stacks.close_screens(outputs.commands.reborrow());
                if let Ok(mut cursor) = outputs.cursor.single_mut() {
                    grab(&mut cursor, CursorGrab::Grabbed);
                }
                self.gesture = MenuGesture::default();
                None
            }
        };
        if *outputs.drag_preview.preview() != self.preview {
            outputs.drag_preview.show(&mut self.preview);
        }
        other
    }
}

pub fn play_screen_event<G: GridStacks, H: Copy, X>(
    frame: &mut GestureInput<G>,
    event: ScreenEvent,
    hover: Hover<H>,
    modifiers: Modifiers,
    at: Duration,
) -> Option<FrameEnd<X>> {
    match event {
        ScreenEvent::Close => return Some(FrameEnd::Closed),
        ScreenEvent::Press(button) => frame.press(button, at, hover, modifiers),
        ScreenEvent::Release(button) => frame.release(button, hover, modifiers),
        ScreenEvent::Key(gesture) => {
            frame.click(hover, gesture, modifiers);
        }
    }
    None
}

#[must_use]
pub fn notches_per_unit(unit: MouseScrollUnit, scale_factor: f32) -> f64 {
    match unit {
        MouseScrollUnit::Line => 1.0,
        MouseScrollUnit::Pixel => NOTCHES_PER_LOGICAL_PIXEL / f64::from(scale_factor),
    }
}
