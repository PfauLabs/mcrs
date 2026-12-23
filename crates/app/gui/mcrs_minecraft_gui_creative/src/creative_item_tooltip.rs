use bevy::prelude::*;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_creative_content::SearchQuery;
use mcrs_minecraft_creative_geometry::{CreativeHit, CreativeTabKind};
use mcrs_minecraft_engine_inventory_menu::{MenuParts, Menus};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_slots::{SlotRef, Slots};
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_inventory_menu::MenuLayout;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_tooltip::AttackBases;
use mcrs_minecraft_item_tooltip::TooltipView;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_text::{Color, IntoText, Text};

use crate::creative_screen_draw::{CreativeLayer, ENTRY_SIZE};
use crate::creative_screen_state::CreativeScreenState;
use crate::creative_tab_content::CreativeTabContent;
use mcrs_minecraft_gui_container::menu_item_tooltip::{
    self, HoveredItem, HoveredStack, MenuItemTooltip, TooltipSlot, TooltipSources, TooltipStyle,
};
use mcrs_minecraft_gui_container::menu_screen_kind::{MenuScreenKind, MenuScreens};
use mcrs_minecraft_gui_primitives::Tooltip;
use mcrs_minecraft_gui_scene::GuiConfig;
use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AddedParts {
    None,
    Tabs,
    TabsAndTags { entry: usize },
}

#[cfg_attr(mcrs_lint, mcrs::alloc_sites(13))]
pub(crate) fn request_creative_item_tooltip(
    player: Query<(&PlayerHolders, &Menus, Option<&Attributes>), With<LocalPlayer>>,
    menus: Query<(&MenuLayout, &MenuParts)>,
    holders: Query<&Slots>,
    mut stacks: Stacks,
    sources: TooltipSources,
    config: Res<GuiConfig>,
    creative: Res<CreativeScreenState>,
    content: Res<CreativeTabContent>,
    (size, pointer, screens): (Res<GuiSize>, Res<GuiPointer>, MenuScreens),
    mut request: Single<&mut Tooltip, With<CreativeLayer>>,
    mut tooltip: Local<MenuItemTooltip>,
) {
    if sources.changed() || creative.is_changed() || content.is_changed() {
        tooltip.forget();
    }
    let Ok((player, player_menus, attributes)) = player.single() else {
        return;
    };
    if screens.on_top(player_menus) != Some(MenuScreenKind::Creative) {
        return;
    }
    let occupant = |slot: SlotRef| holders.get(slot.holder).ok()?.get(usize::from(slot.index));
    let cursor = SlotRef {
        holder: player.cursor,
        index: 0,
    };
    let pointer = pointer.point();
    let geometry = creative.geometry(*size, &content);
    let window = geometry.window();
    let kind = creative.selected().kind();
    let hit = geometry.hit(pointer);
    let menu = player_menus.open();
    let hovered = menu
        .filter(|_| occupant(cursor).is_none())
        .and_then(|menu| {
            let (stack, slot) = if let CreativeHit::GridSlot(slot) = hit {
                (
                    HoveredStack::Value(creative.grid_stack(slot, &content)?),
                    TooltipSlot::Grid(slot),
                )
            } else {
                let entry = hit.menu_index()?;
                let (layout, parts) = menus.get(menu).ok()?;
                let held = layout.entry(entry).and_then(|slot| parts.slot(slot))?;
                (
                    HoveredStack::Entity(occupant(held)?),
                    TooltipSlot::Entry(entry),
                )
            };
            let corner = hit.corner()?;
            Some(HoveredItem {
                menu,
                slot,
                stack,
                bounds: GuiRect::new(
                    window.x.saturating_add(corner.x),
                    window.y.saturating_add(corner.y),
                    ENTRY_SIZE,
                    ENTRY_SIZE,
                ),
            })
        });
    let Some(hovered) = hovered else {
        return;
    };
    let grid = matches!(hit, CreativeHit::GridSlot(_));
    let view = if grid {
        TooltipView::Creative
    } else {
        TooltipView::Standard
    };
    let added = added_parts(hit, kind, &creative);
    let style = TooltipStyle {
        view,
        detail: menu_item_tooltip::tooltip_detail(&config),
        attack: AttackBases::of(
            attributes.map(Attributes::instances),
            attribute_bases(EntityType::Player),
        ),
    };
    let search_text = creative.search_text();
    tooltip.follow(hovered, style, &mut stacks, &sources, |stack, parts| {
        push_added_parts(stack, added, &content, search_text, parts);
    });
    tooltip.request(hovered, pointer, *size, &mut request);
}

fn added_parts(
    hit: CreativeHit,
    kind: CreativeTabKind,
    creative: &CreativeScreenState,
) -> AddedParts {
    match (hit, kind) {
        (CreativeHit::GridSlot(_), CreativeTabKind::Items) => AddedParts::None,
        (CreativeHit::GridSlot(slot), CreativeTabKind::Search)
            if creative.search_text().starts_with('#') =>
        {
            creative
                .grid_search_entry(slot)
                .map_or(AddedParts::Tabs, |entry| AddedParts::TabsAndTags { entry })
        }
        _ => AddedParts::Tabs,
    }
}

fn push_added_parts(
    stack: &ItemStack,
    added: AddedParts,
    content: &CreativeTabContent,
    search_text: &str,
    parts: &mut Vec<Text>,
) {
    if added == AddedParts::None {
        return;
    }
    let tabs = content
        .tabs_holding(stack)
        .map(|tab| Text::translate(content.tab_title_cow(tab), Vec::new()).color(Color::BLUE));
    parts.extend(tabs);
    if let AddedParts::TabsAndTags { entry } = added {
        let query = SearchQuery::new(search_text);
        let tags = content
            .search_tags(entry, &query)
            .map(|tag| Text::text(format!("#{tag}")).color(Color::DARK_PURPLE));
        parts.extend(tags);
    }
}
