use bevy::math::IVec2;
use bevy::prelude::*;
use bevy::time::Real;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_container_gesture::DragPreview;
use mcrs_minecraft_creative_geometry::{
    CreativeGeometry, CreativeHit, CreativePageControls, CreativeTab, CreativeTabKind,
    CreativeTabPicture,
};
use mcrs_minecraft_edit_box::EditBoxFrame;
use mcrs_minecraft_engine_inventory_menu::{MenuParts, Menus};
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_icon::Overlays;
use mcrs_minecraft_player_holders::PlayerHolders;

use crate::creative_screen_state::CreativeScreenState;
use crate::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_font::{ClientLanguage, Font, GlyphStyle, Span};
use mcrs_minecraft_gui_atlas::{GuiAtlasLayout, GuiSpriteId};
use mcrs_minecraft_gui_container::menu_label_text::LABEL_COLOR;
use mcrs_minecraft_gui_container::menu_screen;
use mcrs_minecraft_gui_container::menu_screen_kind::{MenuScreenKind, MenuScreens};
use mcrs_minecraft_gui_item_icon::ItemIcons;
use mcrs_minecraft_gui_item_icon::SlotIcon;
use mcrs_minecraft_gui_menu_draw::draw_edit_box_part;
use mcrs_minecraft_gui_primitives::Shadow;
use mcrs_minecraft_gui_primitives::Tooltip;
use mcrs_minecraft_gui_primitives::draw_sprite;
use mcrs_minecraft_gui_primitives::draw_str;
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::QuadSink;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_scene::gui_clock;
use mcrs_minecraft_gui_screen::{FigurePlacement, ShowsFigure};
use mcrs_minecraft_gui_slots::MenuStacks;
use mcrs_minecraft_gui_slots::ShownDragPreview;

#[derive(Component, Default)]
#[require(GuiLayer = GuiLayer::new(GuiBand::Screen, 4), Tooltip)]
pub struct CreativeLayer;

pub(crate) const ENTRY_SIZE: i32 = 16;
const HIGHLIGHT_INSET: i32 = 4;
const HIGHLIGHT_SIZE: i32 = 24;
const DESTROY_SLOT_KEY: &str = "inventory.binSlot";
const DISABLED_COLOR: u32 = 0xFFA0_A0A0;

pub(crate) fn draw_creative_screen(
    screens: MenuScreens,
    player: Query<(&PlayerHolders, &Menus), With<LocalPlayer>>,
    menus: Query<(&MenuLayout, &MenuParts, Option<&ShowsFigure>)>,
    holders: Query<&Slots>,
    (creative, content): (Res<CreativeScreenState>, Res<CreativeTabContent>),
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    language: Option<Res<ClientLanguage>>,
    drag: Option<Res<ShownDragPreview>>,
    time: Res<Time<Real>>,
    icons: ItemIcons,
    slot_icons: Query<&'static SlotIcon>,
    mut stacks: Local<MenuStacks>,
    text_tooltip: Res<CreativeTextTooltip>,
    (size, pointer): (Res<GuiSize>, Res<GuiPointer>),
    mut layer: Single<(&mut GuiLayer, &mut Tooltip), With<CreativeLayer>>,
) {
    let (layer, request) = &mut *layer;
    layer.redraw();
    request.clear();
    let (Some(atlas), Some(font), Some(language)) = (atlas, font, language) else {
        return;
    };
    let Ok((player, player_menus)) = player.single() else {
        return;
    };
    if screens.on_top(player_menus) != Some(MenuScreenKind::Creative) {
        return;
    }
    let Some((layout, parts, figure)) = player_menus.open().and_then(|menu| menus.get(menu).ok())
    else {
        return;
    };
    stacks.collect(layout, parts, player.cursor, |slot| {
        holders.get(slot.holder).ok()?.get(usize::from(slot.index))
    });
    let no_drag = DragPreview::default();
    let now_ms = gui_clock(&time);
    let frame = CreativeFrame {
        state: &creative,
        content: &content,
        stacks: &stacks,
        drag: drag.as_deref().map_or(&no_drag, ShownDragPreview::preview),
        slot_icons: &slot_icons,
        atlas: &atlas,
        font: &font,
        language: &language,
        now_ms,
        size: *size,
        pointer: *pointer,
        figure: figure.and_then(|figure| figure.0),
    };
    creative_screen(&frame, &icons, &text_tooltip, layer, request);
    if creative.selected().kind() == CreativeTabKind::Search
        && let Some(at) = creative.next_blink_ms(now_ms)
    {
        layer.redraw_at(at);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextTarget {
    Tab(CreativeTab),
    DestroySlot,
}

#[derive(Resource, Default)]
pub(crate) struct CreativeTextTooltip {
    lines: Vec<(TextTarget, Vec<Vec<Span>>)>,
}

pub(crate) fn rebuild_creative_text(
    language: Res<ClientLanguage>,
    content: Res<CreativeTabContent>,
    mut tooltip: ResMut<CreativeTextTooltip>,
) {
    tooltip.lines.clear();
    for (tab, key) in content.tab_titles() {
        let spans = vec![Span::new(language.get(key), WHITE)];
        tooltip.lines.push((TextTarget::Tab(tab), vec![spans]));
    }
    let destroy = vec![Span::new(language.get(DESTROY_SLOT_KEY), WHITE)];
    tooltip.lines.push((TextTarget::DestroySlot, vec![destroy]));
}

impl CreativeTextTooltip {
    fn request(&self, target: TextTarget, pointer: GuiPointer, request: &mut Tooltip) {
        if let Some((_, lines)) = self.lines.iter().find(|(known, _)| *known == target) {
            request.request_lines(pointer.point().ivec2(), lines);
        }
    }
}

struct CreativeFrame<'a> {
    state: &'a CreativeScreenState,
    content: &'a CreativeTabContent,
    stacks: &'a MenuStacks,
    drag: &'a DragPreview,
    slot_icons: &'a Query<'a, 'a, &'static SlotIcon>,
    atlas: &'a GuiAtlasLayout,
    font: &'a Font,
    language: &'a ClientLanguage,
    now_ms: u64,
    size: GuiSize,
    pointer: GuiPointer,
    figure: Option<FigurePlacement>,
}

impl CreativeFrame<'_> {
    fn slot_icon(&self, stack: Entity) -> Option<SlotIcon> {
        self.slot_icons.get(stack).ok().copied()
    }

    fn carried(&self) -> Option<SlotIcon> {
        self.stacks
            .carried()
            .and_then(|stack| self.slot_icon(stack))
    }
}

fn creative_screen(
    frame: &CreativeFrame,
    icons: &ItemIcons,
    text_tooltip: &CreativeTextTooltip,
    layer: &mut GuiLayer,
    request: &mut Tooltip,
) {
    let state = frame.state;
    let geometry = state.geometry(frame.size, frame.content);
    let top_left = geometry.window().ivec2();
    let tab = state.selected();
    let kind = tab.kind();
    let mut out = layer.redraw();
    for other in geometry.tabs().filter(|picture| picture.tab != tab) {
        out.push(local_sprite(top_left, other.area, other.sprite.path()));
    }
    menu_screen::background(frame.atlas, top_left, kind.background(), &mut out);
    if let Some(placement) = frame.figure {
        out.push(GuiQuad::Figure {
            rect: placement.rect,
        });
    }
    if kind == CreativeTabKind::Search {
        state.draw_search(
            EditBoxFrame::new(geometry.search_box(), frame.now_ms),
            &|text| frame.font.str_width(text),
            &mut |part| draw_edit_box_part(frame.atlas, frame.font, &[], part, &mut out),
        );
    }
    if let Some(thumb) = state.thumb() {
        out.push(local_sprite(top_left, thumb.rect, thumb.sprite.path()));
    }
    let selected = geometry.tabs().find(|picture| picture.tab == tab);
    if let Some(picture) = selected {
        out.push(local_sprite(top_left, picture.area, picture.sprite.path()));
    }
    if kind.has_title() {
        draw_str(
            frame.font,
            (top_left + CreativeGeometry::TITLE.ivec2()).as_vec2(),
            frame.language.get(frame.content.tab_title_key(tab)),
            LABEL_COLOR,
            GlyphStyle::default(),
            Shadow::Omitted,
            &mut out,
        );
    }
    let hit = geometry.hit(frame.pointer.point());
    if let Some(controls) = geometry.page_controls() {
        draw_page_controls(frame, top_left, controls, hit, &mut out);
    }
    let others = geometry.tabs().filter(|picture| picture.tab != tab);
    for picture in selected.into_iter().chain(others) {
        draw_tab_icon(frame, icons, layer, top_left, picture);
    }
    draw_slots(frame, icons, layer, geometry, hit);
    if let Some(hovered) = geometry.tab_under(frame.pointer.point()) {
        text_tooltip.request(TextTarget::Tab(hovered), frame.pointer, request);
    }
    request_destroy_tooltip(frame, text_tooltip, request, hit);
    let carried = frame.carried();
    menu_screen::draw_carried(layer, carried, frame.drag, frame.pointer.point().ivec2());
}

fn draw_tab_icon(
    frame: &CreativeFrame,
    icons: &ItemIcons,
    layer: &mut GuiLayer,
    top_left: IVec2,
    picture: CreativeTabPicture,
) {
    let Some(stack) = frame.content.tab_icon(picture.tab) else {
        return;
    };
    let at = top_left + picture.icon.ivec2();
    icons.draw_stack(layer, at, stack, Overlays::None);
}

fn draw_slots(
    frame: &CreativeFrame,
    icons: &ItemIcons,
    layer: &mut GuiLayer,
    geometry: CreativeGeometry,
    hit: CreativeHit,
) {
    let top_left = geometry.window().ivec2();
    let highlight = hit.corner().map(|corner| top_left + corner.ivec2());
    if let Some(at) = highlight {
        layer.push(highlight_sprite(at, "container/slot_highlight_back"));
    }
    for slot in geometry.slots() {
        let Some(corner) = slot.corner() else {
            continue;
        };
        let at = top_left + corner.ivec2();
        if let CreativeHit::GridSlot(index) = slot {
            if let Some(stack) = frame.state.grid_stack(index, frame.content) {
                icons.draw_stack(layer, at, stack, Overlays::Stack);
            }
        } else if let Some(index) = slot.menu_index() {
            draw_entry(frame, at, index, layer);
        }
    }
    if let Some(at) = highlight {
        layer.push(highlight_sprite(at, "container/slot_highlight_front"));
    }
}

fn draw_entry(frame: &CreativeFrame, at: IVec2, index: u16, layer: &mut GuiLayer) {
    if let Some(preview) = frame.drag.entry(index)
        && frame.stacks.carried().is_some()
    {
        menu_screen::draw_previewed_entry(layer, at, preview, frame.carried());
        return;
    }
    match frame.stacks.get(index) {
        Some(stack) => {
            if let Some(slot) = frame.slot_icon(stack) {
                ItemIcons::draw_icon(layer, at, slot.icon, slot.overlay, Overlays::Stack);
            }
        }
        None => {
            if let Some(icon) = menu_screen::empty_icon(index) {
                layer.push(mcrs_minecraft_gui_scene::sprite(
                    at,
                    IVec2::splat(ENTRY_SIZE),
                    icon,
                ));
            }
        }
    }
}

fn request_destroy_tooltip(
    frame: &CreativeFrame,
    text_tooltip: &CreativeTextTooltip,
    request: &mut Tooltip,
    hit: CreativeHit,
) {
    if hit != CreativeHit::DestroySlot || frame.stacks.carried().is_some() {
        return;
    }
    text_tooltip.request(TextTarget::DestroySlot, frame.pointer, request);
}

fn highlight_sprite(at: IVec2, region: &'static str) -> GuiQuad {
    mcrs_minecraft_gui_scene::sprite(at - HIGHLIGHT_INSET, IVec2::splat(HIGHLIGHT_SIZE), region)
}

fn local_sprite(top_left: IVec2, rect: GuiRect, region: &'static str) -> GuiQuad {
    mcrs_minecraft_gui_scene::sprite(
        top_left + IVec2::new(rect.x, rect.y),
        IVec2::new(rect.width, rect.height),
        region,
    )
}

fn draw_page_controls(
    frame: &CreativeFrame,
    top_left: IVec2,
    controls: CreativePageControls,
    hit: CreativeHit,
    out: &mut impl QuadSink,
) {
    draw_page_button(
        frame,
        top_left,
        controls.prev_button,
        "<",
        controls.can_prev(),
        hit == CreativeHit::PrevPage,
        out,
    );
    draw_page_button(
        frame,
        top_left,
        controls.next_button,
        ">",
        controls.can_next(),
        hit == CreativeHit::NextPage,
        out,
    );
    let mut label = StackBuf::new();
    if core::fmt::Write::write_fmt(
        &mut label,
        format_args!("{} / {}", controls.page + 1, controls.page_count),
    )
    .is_ok()
        && let Some(text) = label.as_str()
    {
        let center = top_left + controls.label_top_center.ivec2();
        let x = center.x - frame.font.str_width(text) / 2;
        draw_str(
            frame.font,
            IVec2::new(x, center.y).as_vec2(),
            text,
            WHITE,
            GlyphStyle::default(),
            Shadow::Drawn,
            out,
        );
    }
}

fn draw_page_button(
    frame: &CreativeFrame,
    top_left: IVec2,
    rect: GuiRect,
    label: &str,
    enabled: bool,
    hovered: bool,
    out: &mut impl QuadSink,
) {
    let sprite_id = if !enabled {
        GuiSpriteId::ButtonDisabled
    } else if hovered {
        GuiSpriteId::ButtonHighlighted
    } else {
        GuiSpriteId::Button
    };
    let min = top_left + IVec2::new(rect.x, rect.y);
    draw_sprite(
        &frame.atlas.sprite(sprite_id),
        IRect::from_corners(min, min + IVec2::new(rect.width, rect.height)),
        out,
    );
    let text_x = min.x + (rect.width - frame.font.str_width(label)) / 2;
    let text_y = min.y + (rect.height - 8) / 2;
    draw_str(
        frame.font,
        IVec2::new(text_x, text_y).as_vec2(),
        label,
        if enabled { WHITE } else { DISABLED_COLOR },
        GlyphStyle::default(),
        Shadow::Drawn,
        out,
    );
}

struct StackBuf {
    bytes: [u8; 48],
    len: usize,
}

impl StackBuf {
    const fn new() -> Self {
        Self {
            bytes: [0; 48],
            len: 0,
        }
    }

    fn as_str(&self) -> Option<&str> {
        let bytes = self.bytes.get(..self.len)?;
        core::str::from_utf8(bytes).ok()
    }
}

impl core::fmt::Write for StackBuf {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let rest = self.bytes.get_mut(self.len..).ok_or(core::fmt::Error)?;
        let bytes = text.as_bytes();
        let dst = rest.get_mut(..bytes.len()).ok_or(core::fmt::Error)?;
        dst.copy_from_slice(bytes);
        self.len += bytes.len();
        Ok(())
    }
}
