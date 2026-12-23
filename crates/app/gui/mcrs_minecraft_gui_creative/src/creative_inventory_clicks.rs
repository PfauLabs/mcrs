use core::time::Duration;

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use mcrs_minecraft_container_click::Clicked;
use mcrs_minecraft_container_gesture::{Modifiers, PointerMotion};
use mcrs_minecraft_creative_geometry::{CreativeHit, CreativeTab};
use mcrs_minecraft_engine_inventory_click::MenuTargets;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_gui_screen::CHAT_KEY;
use mcrs_minecraft_gui_screen::InventoryClickSystems;
use mcrs_minecraft_inventory_input::{CreativeArea, InventoryClientSet};
use mcrs_minecraft_widget_kernel::KeyModifiers;

use crate::creative_grid::{CreativeGrid, creative_hover, creative_part};
use crate::creative_screen_input::CreativePointer;
use crate::creative_screen_input::CreativeScreenEdit;
use crate::creative_screen_input::{self, ScrollDrag, SearchPress};
use crate::creative_screen_state::CreativeScreenState;
use crate::creative_search_edit::SearchInput;
use crate::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_gui_container::click_state::{
    self, ClickOutputs, ClickState, FrameEnd, Gestures, LocalStacks, PendingInput, ScreenEvent,
    ScreenInput, ScreenPointer,
};
use mcrs_minecraft_gui_container::gesture_input::{GestureInput, MenuStacksView};
use mcrs_minecraft_gui_container::hover::Hover;
use mcrs_minecraft_gui_container::menu_screen_kind::HandlesCreativeClicks;
use mcrs_minecraft_gui_container::menu_screen_kind::{self, MenuScreenKind};
use mcrs_minecraft_gui_slots::MenuStacks;

pub(crate) struct CreativeInventoryClicksPlugin;

impl Plugin for CreativeInventoryClicksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HandlesCreativeClicks>().add_systems(
            Update,
            click_in_creative_menu
                .run_if(resource_exists::<PendingInput>)
                .run_if(menu_screen_kind::any_menu_screen)
                .after(InventoryClickSystems)
                .before(InventoryClientSet::Predict),
        );
    }
}

#[derive(SystemParam)]
struct CreativeClicks<'w> {
    screen: Option<Res<'w, CreativeScreenState>>,
    content: Option<Res<'w, CreativeTabContent>>,
}

impl CreativeClicks<'_> {
    fn grid(&self) -> Option<CreativeGrid<'_>> {
        Some(CreativeGrid {
            state: self.screen.as_deref()?,
            content: self.content.as_deref()?,
        })
    }
}

#[derive(Clone, Debug)]
enum CreativeEvent {
    Screen(ScreenEvent),
    SelectSearchTab,
    Search(SearchInput),
}

impl From<ScreenEvent> for CreativeEvent {
    fn from(event: ScreenEvent) -> Self {
        Self::Screen(event)
    }
}

impl ScreenInput for CreativeEvent {
    type Part = CreativeHit;

    fn closes(&self) -> bool {
        matches!(self, Self::Screen(ScreenEvent::Close))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageDirection {
    Prev,
    Next,
}

#[derive(Clone, Debug)]
enum CreativeEnd {
    TabReleased(CreativeTab),
    PageTurn(PageDirection),
    Search(SearchInput),
}

#[derive(Clone, Copy, Debug, Default)]
struct CreativePress {
    scroll: ScrollDrag,
    search: SearchPress,
    pressed_page: Option<PageDirection>,
}

impl CreativePress {
    fn is_idle(self) -> bool {
        self.scroll == ScrollDrag::Idle
            && !matches!(self.search, SearchPress::Held(_))
            && self.pressed_page.is_none()
    }

    fn close(&mut self) {
        self.scroll = ScrollDrag::Idle;
        self.pressed_page = None;
    }

    fn follow_pointer(self, at: CreativePointer, tabs: &mut CreativeScreenEdit) {
        if self.scroll == ScrollDrag::Dragging {
            tabs.drag_scroll(at);
        }
        if matches!(self.search, SearchPress::Held(_)) {
            tabs.edit_search(&SearchInput::Drag, at);
        }
    }

    fn finish_without_release(
        &mut self,
        frame: &mut GestureInput<CreativeGrid>,
        end: CreativeEnd,
    ) -> FrameEnd<CreativeEnd> {
        self.scroll = ScrollDrag::Idle;
        self.pressed_page = None;
        frame.skip_release();
        FrameEnd::Other(end)
    }

    fn play(
        &mut self,
        frame: &mut GestureInput<CreativeGrid>,
        event: CreativeEvent,
        hover: Hover<CreativeHit>,
        modifiers: Modifiers,
        at: Duration,
    ) -> Option<FrameEnd<CreativeEnd>> {
        if matches!(
            event,
            CreativeEvent::Screen(ScreenEvent::Release(MouseButton::Left))
        ) {
            self.scroll = ScrollDrag::Idle;
            let pressed_page = self.pressed_page.take();
            if let SearchPress::Held(pressed) = self.search {
                self.search = SearchPress::Released(pressed);
            }
            if let Some(CreativeHit::Tab(tab)) = creative_part(hover) {
                return Some(self.finish_without_release(frame, CreativeEnd::TabReleased(tab)));
            }
            if let Some(direction) = pressed_page
                && creative_part(hover) == Some(page_hit(direction))
            {
                return Some(self.finish_without_release(frame, CreativeEnd::PageTurn(direction)));
            }
        }
        match event {
            CreativeEvent::SelectSearchTab => Some(
                self.finish_without_release(frame, CreativeEnd::TabReleased(CreativeTab::SEARCH)),
            ),
            CreativeEvent::Screen(ScreenEvent::Press(button)) => {
                self.press(frame, button, hover, modifiers, at)
            }
            CreativeEvent::Screen(event) => {
                click_state::play_screen_event(frame, event, hover, modifiers, at)
            }
            CreativeEvent::Search(input) => {
                (!creative_screen_input::swaps_from_search(frame, &input, hover, modifiers))
                    .then_some(FrameEnd::Other(CreativeEnd::Search(input)))
            }
        }
    }

    fn press(
        &mut self,
        frame: &mut GestureInput<CreativeGrid>,
        button: MouseButton,
        hover: Hover<CreativeHit>,
        modifiers: Modifiers,
        at: Duration,
    ) -> Option<FrameEnd<CreativeEnd>> {
        if button == MouseButton::Left {
            self.pressed_page = match creative_part(hover) {
                Some(CreativeHit::PrevPage) => Some(PageDirection::Prev),
                Some(CreativeHit::NextPage) => Some(PageDirection::Next),
                _ => None,
            };
        }
        if button == MouseButton::Left
            && creative_part(hover) == Some(CreativeHit::ScrollBar)
            && frame.grid.is_some_and(CreativeGrid::can_scroll)
        {
            self.scroll = ScrollDrag::Dragging;
        }
        frame.press(button, at, hover, modifiers);
        if button == MouseButton::Left {
            if creative_part(hover) == Some(CreativeHit::SearchBox) {
                return Some(FrameEnd::Other(CreativeEnd::Search(
                    creative_screen_input::search_press(&mut self.search, at, modifiers),
                )));
            }
            self.search = SearchPress::None;
        }
        (matches!(creative_part(hover), Some(CreativeHit::GridSlot(_)))
            && frame.grid.is_some_and(CreativeGrid::searches))
        .then_some(FrameEnd::Other(CreativeEnd::Search(SearchInput::SelectAll)))
    }
}

const fn page_hit(direction: PageDirection) -> CreativeHit {
    match direction {
        PageDirection::Prev => CreativeHit::PrevPage,
        PageDirection::Next => CreativeHit::NextPage,
    }
}

fn creative_key(
    input: &KeyboardInput,
    searches: &mut bool,
    modifiers: KeyModifiers,
) -> Option<CreativeEvent> {
    match input.key_code {
        KeyCode::Escape => Some(CreativeEvent::Screen(ScreenEvent::Close)),
        _ if *searches => Some(CreativeEvent::Search(SearchInput::Key {
            input: input.clone(),
            modifiers,
        })),
        CHAT_KEY => {
            *searches = true;
            Some(CreativeEvent::SelectSearchTab)
        }
        code => click_state::key_event(code).map(CreativeEvent::Screen),
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates the copied or cut search text and the search query of the creative screen"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(4))]
fn click_in_creative_menu(
    mut gestures: Gestures,
    pointer: ScreenPointer,
    stacks: LocalStacks,
    mut items: Option<Stacks>,
    mut world_and_outputs: ParamSet<(
        (Option<MenuTargets>, CreativeClicks),
        (ClickOutputs, CreativeScreenEdit),
    )>,
    mut state: Local<ClickState<CreativeEvent>>,
    mut press: Local<CreativePress>,
    mut menu_stacks: Local<MenuStacks>,
) {
    if stacks.clicked() != Some(MenuScreenKind::Creative) {
        state.reset(&mut gestures);
        *press = CreativePress::default();
        return;
    }
    if state.restart_if_stale(&mut gestures, &mut world_and_outputs.p1().0) {
        *press = CreativePress::default();
        return;
    }
    if state.is_idle(&gestures) && press.is_idle() {
        return;
    }
    let open = stacks.open_menu();
    let (size, gui_pointer) = (pointer.size(), pointer.gui_pointer());
    let at = CreativePointer {
        size,
        mouse: gui_pointer.at(),
    };
    let clicks = world_and_outputs.p0().1;
    let grid = clicks.grid();
    let hover = match grid {
        Some(grid) => creative_hover(grid.hit(size.width, size.height, gui_pointer.point())),
        None => Hover::Menu(Clicked::Outside),
    };
    let mut searches = grid.is_some_and(CreativeGrid::searches);
    let key_modifiers = gestures.key_modifiers();
    state.collect(&mut gestures, hover, |input| {
        creative_key(input, &mut searches, key_modifiers)
    });
    let notches = gestures.wheel_notches(&pointer);
    let mut tabs = world_and_outputs.p1().1;
    if notches != 0.0 {
        tabs.wheel(notches);
    }
    let motion = state.move_pointer(&pointer);
    if motion == PointerMotion::Moved {
        press.follow_pointer(at, &mut tabs);
    }
    let end = match open {
        Some(open) => {
            stacks.collect_stacks(open, &mut menu_stacks);
            let mut motion = Some(motion);
            loop {
                let (mut targets, clicks) = world_and_outputs.p0();
                let grid = clicks.grid();
                let creative_area = grid.map(CreativeGrid::menu_area);
                let shown = (creative_area.as_ref()).and_then(CreativeArea::shown_entries);
                let view = open.read_targets(targets.as_mut(), shown);
                let menu = MenuStacksView {
                    stacks: &menu_stacks,
                    targets: view.as_ref(),
                    items: items.as_mut(),
                };
                let end = state.run_frame(
                    open,
                    menu,
                    |frame, viewer, sent| GestureInput {
                        frame,
                        viewer,
                        grid,
                        creative_area,
                        sent,
                    },
                    hover,
                    motion.take(),
                    |frame, event, hover, modifiers, at| {
                        press.play(frame, event, hover, modifiers, at)
                    },
                );
                let FrameEnd::Other(CreativeEnd::Search(input)) = end else {
                    break end;
                };
                (world_and_outputs.p1().1).edit_search(&input, at);
                if state.has_sent() {
                    break FrameEnd::Open;
                }
            }
        }
        None => state.drain_without_menu(),
    };
    if matches!(end, FrameEnd::Closed) {
        press.close();
    }
    let (mut outputs, mut tabs) = world_and_outputs.p1();
    match state.finish(end, &stacks, &mut outputs) {
        Some(CreativeEnd::TabReleased(tab)) => tabs.select(tab),
        Some(CreativeEnd::PageTurn(PageDirection::Prev)) => tabs.prev_page(),
        Some(CreativeEnd::PageTurn(PageDirection::Next)) => tabs.next_page(),
        Some(CreativeEnd::Search(_)) | None => {}
    }
}
