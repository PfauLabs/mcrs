# RFD 33: Cut the client program, the client GUI and the crates below them

- Authors: andreypfau
- State: prediscussion
- Labels: crate, client, gui

This RFD gives the cut of seven crates that hold a line of `wide-directory`: `client`,
`client_gui`, `client_widget`, `menu_geometry`, `chat_client`, `item_tooltip` and `font`. It
gives the new crates, the witness of each new boundary and the migration steps. Read it before
you move a file of one of these crates. Names in this RFD drop the prefix `mcrs_minecraft_`.

This RFD holds no code. It applies RFD 14 and RFD 26. It changes RFD 5 in the points that
section "The changes to RFD 5" lists.

RFD 81 supersedes the module `column_tints` of `client_terrain`: it does not exist.

## Problem

The seven crates hold 347 entries in seven `src/` directories. The limit of RFD 14 is 15 for
each directory. RFD 26 gives a direction for each crate and no file list. RFD 5 gives a map
for `client_gui`, but three of its crates pass the limit, and its file names are older than
the tree.

## What is known

The author read the facts at commit `a8f72dfd5`. Each `cargo tree` command ran with
`CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER=` in the environment, because the command compiles nothing.

### The counts and the users

The entries come from `ls <crate>/src | wc -l`. The users come from
`cargo tree -i <crate> -e normal --prefix none --workspace | cut -d' ' -f1 | sort -u`. The
last column is the count of crates in the stand-alone tree of RFD 26.

| Crate | Directory | Entries | Crates above it | Stand-alone tree |
|---|---|---|---|---|
| `client_gui` | `crates/app` | 126 | `client` | 517, with `wgpu`, `tokio`, `save` |
| `client` | `crates/app` | 67 | none | 680, with `wgpu`, `winit`, `server` |
| `client_widget` | `crates/rules/ui` | 71 | 15: `chat_client`, `menu_geometry`, `gui_scene`, `gui_primitives`, `gui_item_icon`, `gui_render`, `gui_debug`, `gui_figure`, `client_world`, `client_entity`, `client_control`, `client_gui`, `client`, and 2 crates outside `crates/` | 3 |
| `menu_geometry` | `crates/rules/ui` | 22 | `client_gui`, `client` | 50 |
| `chat_client` | `crates/rules/ui` | 22 | `client_world`, `client_entity`, `client_control`, `gui_debug`, `gui_figure`, `client_gui`, `client`, and 2 crates outside `crates/` | 135 |
| `item_tooltip` | `crates/rules/ui` | 20 | `client_gui`, `client` | 51 |
| `font` | `crates/render/gui` | 19 | `gui_atlas`, `gui_scene`, `gui_primitives`, `gui_item_icon`, `gui_render`, `gui_debug`, `gui_figure`, `client_gui`, `client` | 118 |

The stand-alone trees of the crates that are witnesses below:

| Crate | Tree | It holds | It does not hold |
|---|---|---|---|
| `gui_scene` | 274 | `bevy_window`, `client_widget` | `wgpu`, `network`, `client_world` |
| `gui_primitives` | 275 | `client_widget`, `font` | `wgpu`, `network` |
| `gui_screen` | 81 | `bevy_ecs`, `bevy_input` | `client_widget`, `font` |
| `client_world` | 395 | `tokio`, `network`, `chat_client`, `client_widget` | `wgpu`, `bevy_render`, `bevy_window` |
| `client_control` | 400 | `client_world`, `bevy_window` | `wgpu` |

### Other work on these crates

- **Open pull requests.** `gh pr list --state open` gives one pull request on these crates.
  Pull request 1217 edits `client_gui/src/chat.rs` and `client_gui/src/hotbar.rs`. Pull
  request 1158 edits only `docs/rfd/0005-gui-crates.md`.
- **The generator.** `tools/mcrs_minecraft_update/src/owners.rs` names none of the seven
  crates. Each move of this RFD is a move of files that a person wrote.
- **The docs site.** 73 distinct paths under `docs-site/src` name a file of the seven crates:
  24 files of `client_gui/src`, 26 files of `client/src`, 8 files of `client/tests` and 15
  paths of the other five crates. The command is
  `grep -rhoE 'crates/[a-z/_]*mcrs_minecraft_<crate>/[A-Za-z0-9_/.]+' docs-site/src | sort -u`.
  Each step runs it for the files that it moves, and updates each hit.
- **The state of RFD 5.** Nine crates of RFD 5 exist: `resource_pack`, `font`,
  `container_gesture`, `gui_atlas`, `gui_scene`, `gui_primitives`, `gui_item_icon`,
  `gui_render`, `gui_screen`, and also `gui_debug` and `gui_figure` in `crates/app/gui`. The
  central modules `next_screen`, `follow_menu_events`, `project_menu` and
  `menu_screens_plugin` are in `client_gui` today. Thus step 11 of RFD 5 is not done.

### The method of the edge counts

A script read each file of a `src/`, with the test module removed. It listed the `crate::`
paths, with the `pub use` lines of `lib.rs` resolved, and the workspace crates that the file
names. A second script listed, for each module of `client_widget` and of `chat_client`, the
files of the other crates that name one of its items. Each file list of this RFD comes from
these two lists. The lists show a name, not its position. Thus a placement by determinations 9
and 17 of RFD 14 is marked "to verify": the implementer checks that the one file uses the type
as a parameter or as a result.

### Facts about `client_widget`

- `gui_scene` names only `GuiPoint`. `menu_geometry` names `GuiPoint` and `GuiRect`.
- `gui_primitives` names `GuiExtent`, `GuiRect`, `TooltipRequest`, `TooltipAnchor` and
  `WidgetId`. It names no widget and no layout item.
- `chat_client` names the edit box files, `anchor`, `step` and `length_unit`.
- No file outside `client_gui` names an item of the layout files `child`, `layout_cell`,
  `padding`, `grid`, `grid_child`, `stack`, `row_fill`, `header_content_footer` and
  `text_extent`. In `client_gui`, only screen files name them. No file of the menu host names
  them (`menu`, `menu_draw`, `menu_input`, `leaf_draw`, `scroll_area_draw`, `tab_bar_draw`,
  `edit_box_draw`, `menu_cursor`).
- No widget file names a layout file. The layout files name only geometry files and
  `standard_sizes`.
- `widget_kind` names each widget kernel. Thus each user of `Widgets` pays for each kernel.
- The files `widgets_adopt`, `widgets_draw`, `widgets_edit`, `widgets_focus` and
  `widgets_pointer` each hold one block `impl Widgets` and private helper items. The type
  `Widgets` is in `widgets.rs`. The six files have 1,569 lines.

### Facts about the other crates

- `menu_geometry`: 12 files have the prefix `creative_`, and `visible_tabs` names only them.
  They name `grid`, `background_part` and `texture_rect` of the container part. No container
  file names a creative file.
- `chat_client`: `client_control` names only `MAX_INPUT`, `normalize`, `Outgoing` and
  `Signing`. Its tree holds `client_world`, and `client_world` names `chat_screen`,
  `command_input`, `history`, `log` and `overlay`. Thus `client_control` pays for each file.
- `item_tooltip`: `client_gui` is the one direct user. No file has a dependency that the
  other files do not have, except `resource` in `random_painting_part`.
- `font`: `font_dump_tests` and `inflate_zip` are test modules in `src/`. `font_load_failure`
  has one namer, `font`. `language_error` has one namer, `language`.
- `client`: the lint counts 49 of the 67 entries, because `lib.rs` gates 18 modules with a
  feature or a target. `config` has 9 namers and `block_catalog` has 6. `camera` names
  `input`. `dev`, `dev_knobs`, `local_server`, `light_volume`, `offscreen`, `scene_capture`
  and `screenshot` name `config`.
- `client_gui`: `gesture_input` and `hover` name `creative_clicks` and `creative_grid`.
  `menu_screen_kind` names `creative_tab_content`. `pause_plugin` names `click_state`.
  `crosshair` and `health_hud` name `level_loading_screen`. `options_plugin` names
  `open_start_options`, and that file names `title_screen`. `hud_visibility` has four
  namers: `chat`, `crosshair`, `health_hud` and `hotbar`.

## Determination

None. The maintainer decides the points of section "Open questions".

## Proposal

Each table gives the files of today. "to" marks a placement of step 1 of RFD 26. A count
includes `lib.rs`.

### `client_widget`: five crates

The cause of the width is one crate for five things: the geometry, the edit box, the layout,
the widget kernels and the widget set. Each of the five has a user that takes it without one of
the others.

| Crate | Files | Entries |
|---|---|---|
| `gui_geometry` (new) | `gui_point`, `gui_rect`, `gui_extent`, `axis`, `alignment`, `standard_sizes`; `lerp`, a new file cut from `arithmetic` | 8 |
| `edit_box` (new) | `edit_box`, `edit_box_frame`, `edit_box_highlight`, `edit_box_hint`, `edit_box_look`, `edit_box_part`, `edit_box_run`, `length_unit`, `step`, `anchor` | 11 |
| `gui_layout` (new) | `child`, `layout_cell`, `padding`, `equal_gaps`, `frame`, `grid`, `grid_child`, `header_content_footer`, `row_fill`, `stack`, `text_extent`, `arithmetic` | 13 |
| `widget_kernel` (new) | `checkbox`, `cycle_button`, `slider`, `tab_bar`, `navigation`, `widget_id`, `key_modifiers`, `tooltip_request`, `scroll_area`, `scroll_panel`, `selection_list`, `list_frame`, `widget_list`, `saturate`; `tab` to `tab_bar`; `caption_layout` to `tab_bar`; `widget_event` to `slider`; `round` of `saturate` to `tooltip_request`; `scrollbar` to `scroll_area` after the cut, because `widget` names it today | 15 |
| `client_widget` (the widget set) | `widget`, `widget_kind`, `widgets`, `gui_key`, `widget_value`, `widget_placement`, `widget_sprite`, `button_sprite`, `icon_form`, `overflow`, `gui_input`, `input_device`, `pointer_button`; the five `widgets_*` files to `widgets`; `area_slot` and `tooltip_delay` to `widget`; `widget_push_error`, `pointer_press`, `tab_sprite` and `pointer_shape` to `widgets` | 14 |

Superseded: `checkbox`, `scroll_panel` and `equal_gaps` do not exist, because no screen used them.
Each returns with the first screen that reads it, and so do the slider over a list, the slider that
waits before it stores its value, and the edit box with a filter, a width limit or no editing.

`EditBox` takes one command, `Edit`, and returns `Edited`. The eight edit methods are private, so
the crate `edit_box` shows few functions. `gui_key` and `key_modifiers` map a key to an `Edit`.

Three kernels of `widget_kernel` take one command each. `ScrollArea` takes `ScrollMotion`, `Slider`
takes `SliderInput`, and `TabBar` takes `TabInput` and returns `TabOutcome`. `TabBar` also gives
one `TabFrame` for each tab, so a renderer reads one value. The motions and the single-step
methods are private. The lint `shallow-module` passes because the crate hides more functions than
it shows: 59 hidden and 56 shown by hand. A new shown function needs a design first. The pass
holds only while `navigation` stays in the kernel, because `widgets` is its one reader and the
crate then hides its helpers.

The 70 files of today have one home each: 6, 12, 12, 17 and 23. The five crates are in
`crates/rules/ui`, in layer 4. Each has no Bevy. `gui_geometry` keeps `glam` for
`GuiPoint::ivec2`. `client_widget` keeps `libm`.

#### The geometry holds only what more than one part reads

The first form of step 2 moved eight files and failed. The lint `shallow-module` found the
new crate: it showed 19 of its 19 functions, 9 things, and 9 functions of `GuiRect`. The lint
accepts a crate of value types when each list has at most 7 names. The crate failed on two
lists, for two causes:

- The crate held the tools of one reader as its own interface. The files of the layout are
  the only readers of `round` and `even_split` of `arithmetic`. The files of the widget
  kernels and `widget` are the only readers of `saturate`. By the rule of RFD 17, a group goes
  to the lowest crate that each of its readers holds. Thus `arithmetic` stays with the layout
  and `saturate` stays with the widget kernels. `lerp` has two readers, `GuiRect::align` and
  `LayoutCell::place`, so it goes to `gui_geometry` in its own file.
- `GuiRect` gave one fact in two forms. `min` returned `x` and `y`, and `max` returned
  `right()` and `bottom()`. The 28 callers, all in `client_gui`, used the pair only to make an
  `IRect` from two corners. `min` and `max` go, and each caller makes the `IRect` from the four
  edges. The result is the same rectangle.

After the change the crate shows 12 of its 13 functions and no list is longer than 7. `GuiRect` shows 7
functions, which is the limit. A new property of `GuiRect` needs a design, not one more
function.

These homes failed a measurement and are not the design:

- `gui_scene` and `gui_primitives` are in `crates/render`. `client_widget` is in layer 4, so
  the edge would go up.
- `menu_geometry` has a stand-alone tree of 50 crates and 22 entries. `client_widget` has a
  tree of 3.
- The geometry and the layout in one crate have 20 entries. A count of the functions gives
  about 33 shown and about 20 hidden, so the lint finds that crate too. The author did not
  build that crate.
- The geometry in `widget_kernel` gives 23 entries, and `gui_scene` then pays for each widget
  kernel.

The edges go one way: `edit_box`, `gui_layout` and `widget_kernel` take `gui_geometry`.
`client_widget` takes `widget_kernel` and `edit_box`. `client_widget` does not take `gui_layout`.

The witness for each pair, by determination 15 of RFD 14:

| Pair | Witness | It builds with | It builds without |
|---|---|---|---|
| `gui_geometry` and each other part | `gui_scene`, `menu_geometry` | `gui_geometry` | the other four |
| `edit_box` and `gui_layout` | `chat_client` | `edit_box` | `gui_layout` |
| `edit_box` and `widget_kernel` | `chat_client` | `edit_box` | `widget_kernel` |
| `edit_box` and `client_widget` | `chat_client` | `edit_box` | `client_widget` |
| `widget_kernel` and `gui_layout` | `gui_primitives` | `widget_kernel` | `gui_layout` |
| `widget_kernel` and `client_widget` | `gui_primitives` | `widget_kernel` | `client_widget` |
| `gui_layout` and `client_widget` | `gui_menu` of RFD 5 | `client_widget` | `gui_layout` |

The last witness does not exist today. Thus the cut of `gui_layout` comes after the move of
`gui_menu`. `chat_client` is a witness for the bot: `client_world` takes `chat_client`, and
its tree then holds `edit_box` and no widget set.

The widget set closes only with reading C of RFD 14 (determination 22): an impl is in the file
of its type. The result is a file `widgets.rs` of about 1,570 lines. Without that placement the
widget set has 18 entries, and no user takes a part of `Widgets`. The maintainer decides this
point (open question 1).

### `menu_geometry`: two crates

| Crate | Files | Entries |
|---|---|---|
| `menu_geometry` | `menu_geometry`, `entry_corner`, `entry_layout`, `grid`, `inventory_entries`, `menu_labels`, `title_position`, `background_part`, `texture_rect` | 10 |
| `creative_geometry` (new, `crates/rules/ui`) | the 11 files `creative_*` and `visible_tabs` | 13 |

`creative_geometry` takes `menu_geometry`. The witness is `gui_container`: it builds with
`menu_geometry` and without `creative_geometry`. The witness exists after the move of
`gui_container`, which is the amendment of RFD 5. Thus the cut waits for that move (step 5 of
RFD 26).

### `chat_client`: placement, then one cut

Placement, to verify: `click_mode`, `input_style`, `outcome` and `style_click` to
`chat_screen`; `abilities` to `command_input`. The function `normalize` has one caller in the
crate and one caller outside it, so it keeps its file. The result is 17 entries.

The cut: the outgoing line below the chat screen.

| Crate | Files | Entries |
|---|---|---|
| `chat_message` (new, `crates/rules/ui`) | `max_input`, `normalize`, `outgoing`, `signing`, `closed`, `history_change` | 7 |
| `chat_client` | `chat_screen`, `command_input`, `entries`, `history`, `key`, `log`, `overlay`, `suggestion_menu`, `tab_direction`, `unsent_draft` | 11 |

`chat_message` has the dependency `mcrs_command_reader` only. The remainder has `command`,
`command_graph`, `item`, `protocol_game` and `edit_box`. The witness is
`client_control`. Its tree holds `client_world`. The chat part of `client_world` is now the crate
`client_chat` (RFD 34, open question 1), and `client_control` takes `SendChat` from `client_world`
and nothing from `client_chat`. Thus its tree holds `chat_message` and no `chat_client`.

### `item_tooltip`: placement only

RFD 26 gives no cut. Placement, to verify: `decimal` to `attribute_parts`; `item_name` to
`name_part`; `enchantment_entry` and `map_summary` to `tooltip_inputs`; the functions of
`name_part`, `profile_part` and `random_painting_part` to their one caller,
`append_tooltip_parts`. The result is 13 entries.

### `font`: placement only

1. `font_dump_tests` moves to `tests/it`. Its helper `inflate_zip` moves with it. `client_gui`
   holds a second `inflate_zip` with the same body; the one copy that stays is the copy of the
   crate that reads the jar.
2. `font_load_failure` to `font`, and `language_error` to `language`, to verify.

The result is 15 entries. The test names `Toggle` of `font_definition` and `ImageSource` of
`font_glyph`. If one of them is not public, the test stays a unit test in the file of the item
that it tests, and it does not widen the interface. If one of the two placements fails, the
crate has 16 entries, and open question 5 applies.

### `client_gui`: the map of RFD 5 with three more cuts

The file lists of RFD 5 are older than the tree. This table is the map for the 126 files of
today. The crates of layer 7 are in `crates/app/gui`. `gui_menu` and `gui_menu_draw` are in
`crates/render/gui`.

| Crate | Files | Entries |
|---|---|---|
| `gui_menu` | `menu`, `menu_event`, `menu_event_kind`, `menu_input`, `menu_input_systems`, `menu_plugin`, `cursor_grab`, `edit_input`, `search_input`, `lays_out`, `widget_screen`, `widgets_of`, `lay_out_widget_screen`, `option_caption`; `menu_cursor` to `menu_plugin` | 15 |
| `gui_menu_draw` (new in this RFD) | `menu_draw`, `leaf_draw`, `scroll_area_draw`, `tab_bar_draw`, `edit_box_draw`, `menu_draw_plugin` (new), `menu_draw_systems` (new) | 8 |
| `gui_slots` (new in this RFD) | `menu_stacks`, `slot_icon_plugin`, `draw_gate`, `shown_drag_preview` | 5 |
| `gui_container` | `click_state`, `container_draw`, `container_screen`, `gesture_input`, `hover`, `inventory_clicks`, `item_key_codes`, `menu_background`, `menu_item_tooltip`, `menu_label_text`, `menu_screen`, `menu_screen_kind`, `open_start_inventory`; `close_menu_screen` and `follow_open_menu` to `container_screen`; `wheel_notches` to `click_state` | 14 |
| `gui_creative` | `creative_clicks`, `creative_grid`, `creative_inventory_clicks`, `creative_item_tooltip`, `creative_screen_draw`, `creative_screen_input`, `creative_screen_plugin`, `creative_screen_state`, `creative_search_edit`, `creative_search_index`, `creative_tab_content`, `loaded_creative_report`; `creative_screen_edit` and `creative_pointer` to `creative_screen_input`; `creative_tab_view` to `creative_screen_state`; `creative_stitch_requests` and `creative_screen_open` to `creative_screen_plugin` | 13 |
| `gui_hud` | `health_hud`, `game_mode_switcher`, `crosshair`, `attack_indicator`, `aim`, `spectator_blocks`, `hotbar`, `chat`, `chat_input`, `chat_suggestions`, `chat_view`, `hud_visibility` | 13 |
| `gui_options` | `options_screen`, `option_screen`, `option_sub_screen`, `accessibility_settings_screen`, `controls_screen`, `mouse_settings_screen`, `video_settings_screen`, `options_plugin`, `follow_option_screen`, `lay_out_option_screen`, `max_gui_scale`; `menu_options_systems` to `options_plugin` | 12 |
| `gui_session` | `title_screen`, `title_draw`, `title_plugin`, `show_title_screen`, `disconnected_screen`, `level_loading_screen`, `message_screen`, `session_screens`, `session_screens_plugin`, `open_start_options`; `title_screen_state` to `title_screen`; `follow_title_screen` and `lay_out_title_screen` to `title_plugin`; `follow_disconnected_screen` to `session_screens_plugin`; `world_screen` (the marker `WorldScreen`) and the test module `session_test_app` | 13 |
| `gui_in_world` (new in this RFD) | `pause_screen`, `pause_overlay`, `pause_plugin`, `death_screen`, `death_screen_plugin`, `open_start_pause`; `follow_pause_screen`, `follow_pause_overlay` and `open_pause_screen` to `pause_plugin`; the test module `in_world_test_app` | 8 |
| `gui_worlds` | `select_world_screen`, `create_world_screen`, `delete_world_screen`, `world_entry`, `world_rows`, `world_list_error_screen`, `follow_list_answer`, and `worlds_plugin` from `menu_screens_plugin`; `follow_select_world` and `lay_out_select_world` to `select_world_screen`; `follow_create_world` and `lay_out_create_world` to `create_world_screen`; `follow_delete_world` to `delete_world_screen`; `follow_world_list_error` to `world_list_error_screen`; the test module `worlds_test_app` | 10 |
| `client_entity_view` (see `client`) | `sign_text` | |
| tests of `gui_creative` | `creative_screen_tests`, `creative_screen_view_tests`, `creative_item_tooltip_tests`, and `creative_test_app` in `tests/it` | not in `src/` |
| end | `next_screen`, `follow_menu_events`, `project_menu`, `screen_bridge`, `menu_screens_plugin` (step 11 of RFD 5); `menu_test_app` (each crate gets the builder that its tests use; the tests of the whole stack go to `tests/it/menus` of `client`); `inflate_zip`; `lib` | |

`crates/app/gui` then holds 10 crates, and `crates/render/gui` holds 10.

**The cuts that RFD 5 does not have.** RFD 5 gives `gui_menu` 17 files, and `gui_container`
and `gui_creative` 16 files each. Its `gui_session` has 24 files with the files of today.

| New crate | The cut | Witness |
|---|---|---|
| `gui_menu_draw` | The draw of a menu, apart from its state, its input and its plugin. It takes `gui_menu`. `menu_plugin` names no draw file. | `gui_container` and `gui_hud` build with `gui_menu` and without `gui_menu_draw`. They name `cursor_grab` and `menu_input` only. |
| `gui_slots` | The stacks of the open menu, the slot icons and their draw gate, below the container screens. This is the shape of the plugin rule of RFD 26: the state is the lower part. | `gui_hud` builds with `gui_slots` and without `gui_container`. `hotbar` names `menu_stacks` and `draw_gate` only. |
| `gui_in_world` | The pause and the death screens, apart from the title and the session flow. No edge exists between the two sets. | `gui_worlds` builds with `gui_session` and without `gui_in_world`. It names `title_screen`, `show_title_screen`, `disconnected_screen` and `session_screens`. |

The hotbar moves from `gui_container` of RFD 5 to `gui_hud`, because it draws over a world
with no screen.

**The plugin of `gui_menu_draw`.** A crate registers its own systems in its own plugin. Today
`MenuScreensPlugin` of `client_gui` registers the draw system of `menu_draw`. Step 15 moves
that registration.

- `menu_draw_systems` holds the public set `MenuDrawSystems`. It follows `menu_input_systems`
  of `gui_menu`: one set, one file.
- `menu_draw_plugin` holds the public plugin `MenuDrawPlugin`. The plugin adds the draw system
  to `PostUpdate`, in `GuiPhase::Draw` and in `MenuDrawSystems`. The run condition of today
  moves with the system, without a change.
- The draw system stays `pub(crate)`. No crate above names it.
- The crate that registers the message draw and the title draw keeps their chain and adds
  `.after(MenuDrawSystems)`. That crate is `client_gui` today and `gui_session` after step 20.
  Each of them names `MenuLayer` of `gui_menu_draw` already, so the order adds no edge.
- The three draw systems write three different layer entities. The order carries no data. It
  only keeps the schedule the same in each run, as the chain of today does.
- The program adds `MenuDrawPlugin` beside `MenuPlugin` in `native.rs` of `client`. The two
  test apps of `client_gui` that add `MenuPlugin` add `MenuDrawPlugin` too.
- `gui_menu_draw` then has 8 entries: five draw files, the plugin, the set and `lib`.

**The tests of the menu cut.** A test stays in the file of the item that it reads. A fixture
goes to the lowest crate that sees each item that it reads. No interface becomes wider for a
test. Neither new crate gets a file `menu_test_app` and neither gets a directory `tests/it`.

| Test | Home | Fixture after the move |
|---|---|---|
| The clipboard test of `menu_input` | Test module of `menu_input` in `gui_menu` | No change. It builds no app. |
| The five tests of `menu_plugin` | Test module of `menu_plugin` in `gui_menu` | The test spawns `ScreenEntry { replace: ScreenReplace::All }`, `EscapeRule::Refuse` and `Menu`. These are the parts of `ScreenBridge` that the input reads. The test reads its menu with a query for `Menu`. It names no `ScreenBridge` and no `shown_menu`. |
| The draw tests of `menu_draw`, `scroll_area_draw` and `tab_bar_draw` | Test module of the same file in `gui_menu_draw` | `ATLAS` of `gui_test_assets` in `gui_primitives`. |
| The caret test of `menu_draw` | Test module of `menu_draw_plugin` in `gui_menu_draw` | A private function of that test module builds the app. See below. |

- **The atlas.** `ATLAS` of `gui_test_assets` is the atlas with no stitch request. A stitch
  request only adds a region. Each widget sprite and each texture of `GuiTextureId` loads
  without a request. The draw tests read only those. Thus no new fixture atlas is necessary.
  The dev-dependency is `gui_primitives` with `test-support`, as in RFD 5.
- **The caret test.** It shows that the caret blinks with no input. The cause is the run
  condition of the plugin, so the test is a test of `menu_draw_plugin`. Its app has
  `GuiScreenPlugin` and `MenuDrawPlugin`, the atlas layout and the font of `gui_test_assets`,
  `GuiSize`, `WorldShown::Hidden` and the real-time clock. The test spawns one entity with
  `ScreenEntry`, `MenuLayer` and a `Menu` with one edit box, and it sets the focus with
  `Widgets::focus_initial`. Then it steps the clock by 300 ms two times and compares the quads
  of the layer, as today. It names no `title_app`, no `Screen` and no item of `client_world`.
- **The builders of `client_gui`.** Until step 20, `menu_test_app` of `client_gui` stays whole.
  Step 20 gives the shared steps of the builder to `gui_test_app` in `gui_primitives`:
  `menu_app`, `menu_app_without_assets`, `tap_escape`, `click`, `press`, `type_text`,
  `advance`, `grab_mode`, `shown_menu`, `caption` and `drained`. Each new crate has a test
  module with its own app on `menu_app`: `session_test_app`, `in_world_test_app` and
  `worlds_test_app`. The atlas test and the six tests of the whole stack move to `tests/it/menus`
  of `client`, which builds the same plugins as `native.rs`. `shown_menu` reads only public
  items of `gui_menu`, so it needs no wider interface.
- **The order of the session systems.** `gui_session` has a public set `SessionSystems` for
  `follow_session`. `gui_worlds` orders its systems after that set, because `follow_session`
  takes private parameter types and its name stays `pub(crate)`.
- **The kind of a world screen.** `gui_session` holds the component `WorldScreen`, with the
  kinds `List` and `Dialog`. The world screens of `gui_worlds` carry it, and the session flow
  reads it. The session flow names no world screen, so the edge from `gui_session` to
  `gui_worlds` does not exist.
- **The inventory clicks set.** `InventoryClickSystems` moves from `gui_container` to
  `screen_systems` of `gui_screen`, with `FigurePlacementSystems`. `gui_screen` has 15 entries.
  The pause screen orders itself against that set without an edge to `gui_container`.
- **The orphan fixtures.** `font.json` goes to `tests/fixtures/vanilla` of `font`, and
  `sign_sides` goes to `tests/fixtures/vanilla` of `client_entity_view`. The dump task and the
  two specifications name the new paths.
- **No dev-dependency cycle.** `gui_menu` has no dev-dependency of its own. `gui_menu_draw`
  has one, `gui_primitives` with `test-support`, and `gui_primitives` is below both crates.
- **The interface.** The five draw files name only `Menu` of `gui_menu`, and each field of
  `Menu` is public today. The items of the 14 files that the screen crates name become `pub`,
  as RFD 5 lists them. No item becomes `pub` for a test only.
- **The counts.** `gui_menu` has 15 entries: 14 files and `lib`. `gui_menu_draw` has 8.

**The edges that a step must remove before its move.** Each is a change of design, not a move.

- `gesture_input`, `hover`, `menu_screen_kind` and `creative_clicks` name each other. Step 19 removes
  the edges in `client_gui`, before the move.
  `GestureInput` takes a type parameter that implements `GridStacks`, and `NoGrid` is the one empty
  host. `gui_creative` gives `CreativeGrid` as the parameter. The map from `CreativeHit` to
  `GestureHit` moves from `creative_clicks` to `hover`, with `CreativeTarget`. `GridStacks` and
  `NoGrid` live in `hover`, and `ContainerScreen` lives in `menu_screen_kind`. Each of the two
  places removes one cycle of modules in `gui_container`.
  `MenuScreens` reads the resource `HandlesCreativeClicks`, which `CreativeInventoryClicksPlugin`
  inserts, and it reads `CreativeTabContent` no more. The answers of both click systems do not
  change.
  `Hover::Creative` still holds `CreativeHit` of `menu_geometry`. Open question 8 states the
  cost for step 23, and step 23 closes it.
- `pause_plugin` names `click_state`. The fact that it reads moves to `gui_screen`, or the
  pause reads the screen stack.
- The screen stack gives the fact that the HUD is hidden. `HidesHud` is a marker component in
  `gui_screen`, beside `WorldPause`, `EscapeRule` and `Backdrop`. `LevelLoadingScreen`
  requires it. `crosshair` and `health_hud` query `HidesHud` and name `LevelLoadingScreen` no
  more. `HudVisibility`, its F1 key and `hud_hidden` stay in `client_gui` until step 18
  creates `gui_hud`, and they move there with `hud_visibility`. Superseded by RFD 84: a fact that
  several client crates read lives in the session crate, so `HudVisibility` and
  `hud_hidden` are in `mcrs_minecraft_client_session`, and the name tag reads them there. The text that follows up to
  `client_gui` is the old decision. No third crate reads `HudVisibility`: the name tag has its own resource
  `NameTagVisibility` in `client_entity_view`, and the program sets it from `HudVisibility`.
  Thus `client_entity_view` no longer depends on `client_gui`. The pair `gui_chat` and `gui_hud` has no
  witness, because no crate takes one without the other. Thus no crate `gui_chat` exists, and the
  four files of the chat go into `gui_hud`.
- `close_top_screen` moves into `gui_screen_plugin`, the one file that registers it. It stays
  a public system of `gui_screen`, and the three screens that order against it do not change.
- `open_start_options` moves to `gui_session`, and `options_plugin` names it no more. The
  session plugin orders it.
- The three test files of the creative screen move to `tests/it` of `gui_creative`. They use
  the public plugin and the public state. A test that needs a private item stays a unit test
  in the file of that item.

### `client`: the program and ten library crates

The program keeps `main`, the assembly for the native target and for the web, the window, the
input devices and the process options (leaf rule 1 of RFD 26). The ten crates are in a new
sub-group directory `crates/app/client`, so that `crates/app` holds 6 members.

| Crate | Files | Entries | Criterion and witness |
|---|---|---|---|
| `client` (the program) | `main`, `native`, `web`, `app_nap`, `config`, `game_directory`, `options`, `window_options`, `input`, `hand_keys_plugin`, `control`, `client_terrain_plugin`, `show_world`, `vanilla` | 15 | Leaf rule 1 |
| `client_headless` | `headless`, `client_core_plugins` | 3 | Step 4, profile "Bot". A new row of `crates/profiles.json` refuses `wgpu`, `bevy_render`, `bevy_window` and `winit` for this crate. |
| `client_dev` | the 13 files `dev` and `dev_*` | 14 | Step 2, feature `dev`. The build with the feature off does not hold the crate or its 7 dependencies. |
| `client_local_server` | `local_server`, `world_list`, `test_support` | 4 | Step 2, feature `singleplayer`. The build with the feature off does not hold `server`. |
| `client_scene_capture` | `scene_capture`, `scene_record` | 3 | Step 2, feature `scene` |
| `client_capture` | `screenshot`, `offscreen`, `settle` | 4 | The web build does not take it. `client_scene_capture` takes it. |
| `client_terrain` | `block_catalog`, `cave`, `column_tints`, `loader`, `mesh_queue`, `section_drawn`, `sections`, `stream`, `stream_focus`, `streaming`, `tint`, `terrain_debug_entry`, `title`, `loader_tests` | 15 | RFD 26, the row of `client`: the terrain stream. `client_dev`, `client_entity_view` and `client_capture` take it. |
| `client_light` | `light_volume`, `light_color_plugin` | 3 | Own dependencies `light_engine`, `light_render`, `light_color`, `chunk` |
| `client_sky` | `sky`, `sky_state`, `frozen_clocks` | 4 | RFD 26, the row of `client`: the sky. Own dependencies `environment`, `fog`, `dimension` |
| `client_entity_view` | `entities`, `local_player_body`, `player_skins`, `skin_download`, `name_tag`, `glyph_page`, `sign_text`, and `sign_text` of `client_gui` as `sign_text_layout` | 9 | RFD 26, the row of `client`: the entity and name view. Own dependencies `entity_render`, `skin_textures`, `pose` |
| `client_camera` | `camera`, `camera_distance` | 3 | `client_sky` takes it without `client_terrain`. `client_capture` and `client_entity_view` take it with `client_terrain`: `client_capture` reads `Streaming`, and `client_entity_view` reads `BlockCatalog`. |
| `client_options` (exists, `crates/rules/ui`) | `options_file` | | Step 3. The file uses Bevy today, so the move needs a change first. |

The 66 files of today have one home each. Three feature parts lower no count of the lint,
because the lint does not see a gated module. They lower the full count, which is the target.

**The edges that a step must remove before its move.**

- `config` has 9 namers, and seven of them leave the program. A library crate cannot name
  the program. `AGENTS.md` says that configuration comes through the plugin. Thus each
  library plugin gets its settings as fields, and the program maps the process options to
  those fields. `Knobs` and `MAX_VIEW_DISTANCE` are two of the names. This is a change of
  design in the program, and it comes first.
- `camera` names `input`. The value that the camera reads becomes a resource of
  `client_camera`, and `input` writes it.
- `sky` and `stream` name `vanilla`. The items that they read move to the crate that owns
  the concept, or the program gives them through the plugin.
- `block_catalog` names `client_gui`. That name moves to a GUI crate of the table above.

**The pairs.** RFD 26 names the terrain stream, the sky, the entity and name view and the
headless group as parts, and the three feature parts. This RFD adds `client_light`,
`client_camera` and `client_capture`. `client_camera` has one user that does not take
`client_terrain`: `client_sky`. `client_light`, `client_sky`, `client_entity_view` and `client_capture` have
one user each: the program. Thus the pairs between them have no production witness. Leaf rule
1 is the only criterion for them: the program holds no plugin that a second program can use.
The maintainer decides whether leaf rule 1 is enough for the three additions (open question 2).

**The profiles.** The profile "Bot" gives `client_headless`. The profiles "Model and structure
viewer" and "Online world map" give no cut in this scope. Each file of the terrain stream
names `client_world` or a Bevy resource of the program, and these profiles refuse layer 5.
`font` and `gui_geometry` have no Bevy and no `network`, so both profiles can take them today.
One row of the profile check keeps that true for `font`: the root crate `font` refuses
`bevy_render`, `bevy_window`, `network` and `tokio`.

### The changes to RFD 5

RFD 5 is in the state prediscussion. Its pull request 1158 is open. The author of RFD 5 makes
these changes in that pull request, with this RFD as the reason.

- The crate table gets `gui_menu_draw`, `gui_slots` and `gui_in_world`. The total is 20, because `gui_chat` of RFD 5 does not exist. Its four files go into `gui_hud`.
- Step 16 of RFD 5 gives `gui_menu` a test module `menu_test_app` with the builder `menu_app`
  for the caret test. That module ends. The caret test is a test of the draw plugin, which is
  in `gui_menu_draw`, and `gui_menu` has no free entry. The builder has one user, so it is a
  private function of that test module. `gui_menu` has 14 files, not 17.
- The hotbar is a file of `gui_hud`. `slot_icon_plugin`, `menu_stacks` and `draw_gate` are
  files of `gui_slots`.
- `sign_text` moves to `client_entity_view`, not to `client` (determination 8).
- The sentence "15 is a guide, not a rule" of section "Objections" ends, and so does the
  sentence about a finding that a new crate keeps. Determination 12 of RFD 5 already says so.
- The amendment "No cut into two crates" of `menu_geometry` gets the name of the crate,
  `creative_geometry`.

## Migration

Each step is one job of one implementer and one commit. Each step updates `docs/crates.md`,
the workspace manifest and the hits of the docs site. Each step that removes the last entry
above 15 of a crate removes its line of `.deslop-please.allow`. A step that changes a crate
`*client*` or `*gui*` runs the skill `run-client`.

Pull request 1217 edits `chat.rs` and `hotbar.rs`. Steps 3 and 13 edit the `use` lines of one
of the two files, and step 18 moves both. Steps 3, 13 and 18 come after the merge of pull
request 1217, or pull request 1217 rebases onto the moved files. Step 18 moves the two files
with `git mv`, so the rename detection of Git keeps the diff of pull request 1217 applicable. Step 15 edits one `use` line of `chat.rs`, because `chat` names `edit_box_draw`,
which moves to `gui_menu_draw`. The lead accepts this conflict: the rebase of that one line is
trivial, so step 15 does not wait for pull request 1217. Each other step edits neither file.
Thus steps 1, 2, 5, 6 and 8 to 12 can start now.

| Step | Crates | Content | Entries before and after | Witness to check | Conflicts |
|---|---|---|---|---|---|
| 1 | `client_widget` | Placement: the five `widgets_*` files, the six small types of the widget set, and `tab`. No other crate changes. | 71 to 59 | none | 2, 3, 4, 16 |
| 2 | `client_widget`, `gui_geometry`, the `use` lines of 9 crates, and 28 call sites of `client_gui` | Move the geometry: six files, and `lerp` cut from `arithmetic`. `arithmetic` and `saturate` stay. `GuiRect::min` and `GuiRect::max` go; their 28 callers in `client_gui` use the four edges. The hub step; it goes alone. | 59 to 53; new 8 | `cargo tree -i mcrs_minecraft_client_widget` does not list `gui_scene` and `menu_geometry` | each step that edits a GUI file |
| 3 | `client_widget`, `edit_box`, `chat_client`, `client_gui` | Move the edit box. It edits the `use` lines of `chat.rs`. | 53 to 43; new 11 | the tree of `chat_client` holds `edit_box` and no `client_widget` | 2, 4, 1217 |
| 4 | `client_widget`, `widget_kernel`, `gui_primitives`, `client_gui` | Move the kernels and `saturate`. `scrollbar` goes into `scroll_area`. `ScrollArea`, `Slider` and `TabBar` take one command each. The step needs the answer to open question 7. | 31 to 14; new 15 | the tree of `gui_primitives` holds `widget_kernel` and no `client_widget` | 2, 3 |
| 5 | `font` | The test leaves `src/`; two placements. | 19 to 15 | none | none |
| 6 | `item_tooltip` | Placement. | 20 to 13 | none | none |
| 7 | `chat_client` | Placement. | 22 to 17 | none | 3 |
| 8 | `client` | The settings of each plugin as fields; `config` loses its seven namers outside the program. `camera` reads its own resource. | 67 to 67 | none | 9 to 12 |
| 9 | `client`, `client_headless`, `xtask` | The headless group and its profile row. | 67 to 65; new 3 | the profile check | 8 |
| 10 | `client`, `client_camera`, `client_terrain`, `client_light`, `client_sky` | In this order, one commit for each crate. The tests read the private arena state, so `loader_tests` stays in `src/` until the arena packing becomes a kernel crate. | 65 to 44 | the tree of `client_sky` holds `client_camera` and no `client_terrain` | 8, 11, 12 |
| 11 | `client`, `client_entity_view`, `client_capture`, `client_scene_capture` | The entity and name view; the capture tools. | 44 to 32 | the tree of `client` without the feature `scene` holds no `client_scene_capture` | 10, 22 |
| 12 | `client`, `client_dev`, `client_local_server`, `client_options` | The two feature parts and `options_file`. | 32 to 15 | the tree of `client` with `--no-default-features` holds no `client_local_server`, no `server` and no `client_dev` | 10, 11 |
| 13 | `client_gui`, `gui_screen`, `client_entity_view`, `client` | `HidesHud` to `gui_screen`; `close_top_screen` into `gui_screen_plugin`; `NameTagVisibility` for the name tag (superseded by RFD 84); the fact that `pause_plugin` reads; `open_start_options`. | 126 to 126; `gui_screen` 15; `client_entity_view` 12 to 13 | none | 1217, 17, 18 |
| 14 | `client_gui`, `client_world`, `client` | Step 11 of RFD 5: the world screens as entities; the central modules end. | 125 to about 121 | none | 20, 21 |
| 15 | `gui_menu`, `gui_menu_draw`, `client_gui`, `client` | Step 16 of RFD 5, as two crates. 14 files go to `gui_menu`, and `menu_cursor` goes into `menu_plugin`. Five draw files go to `gui_menu_draw`, with the new `menu_draw_plugin` and `menu_draw_systems`. `MenuScreensPlugin` loses the menu draw and orders the message and title draw after `MenuDrawSystems`. `native.rs` adds `MenuDrawPlugin`. The tests move as the section "The tests of the menu cut" says. The step edits one `use` line of `chat.rs`. | 20 files leave `client_gui`; new 15 and 8 | the tree of `gui_menu` holds no `gui_menu_draw` | each later GUI step; 8 to 12 by `native.rs`; 1217 by one line of `chat.rs` |
| 16 | `client_widget`, `gui_layout`, `client_gui` | Done: `gui_layout` has 13 entries, `client_widget` has 14, and the tree of `gui_menu` holds `client_widget` and no `gui_layout`. | 26 to 14; new 13 | the tree of `gui_menu` holds `client_widget` and no `gui_layout` | 15 |
| 17 | `gui_slots` | The stacks of the open menu, the slot icons and their draw gate. The test of `slot_icon_plugin` that reads `hotbar` and `container_draw` goes to `container_draw`, the file that sees both. At step 19, `gui_container` takes `gui_hud` as a dev-dependency for it. | new 5 | none new | 18, 19 |
| 18 | `gui_hud` | Step 18 of RFD 5, with the HUD. It moves the four files of the chat, `hotbar.rs` and `hud_visibility`. | new 13 | the tree of `gui_hud` holds `gui_slots` and no `gui_container` | 1217, 19 |
| 19 | `gui_container`, then `gui_creative` | Steps 17, 20 and 21 of RFD 5. The creative tests leave `src/`. | new 14 and 13 | the tree of `gui_container` holds no `gui_creative` | 18, 23 |
| 20 | `gui_options`, `gui_session`, `gui_in_world` | Step 23 of RFD 5, with the pause and the death screens apart. | new 12, 13 and 8 | the tree of `gui_session` holds no `gui_in_world` | 13, 14 |
| 21 | `gui_worlds`, `client`, workspace | The world screens; `client_gui` ends. | 126 to 0; new 10 | the tree of `gui_worlds` holds `gui_session` and no `gui_in_world` | 20 |
| 22 | `client_entity_view` | `sign_text` of `client_gui` arrives. It can come at each point after step 11. | 8 to 9 | none | 11 |
| 23 | `menu_geometry`, `creative_geometry`, `gui_creative` | The creative geometry. | 22 to 10; new 13 | the tree of `gui_container` holds `menu_geometry` and no `creative_geometry` | 19 |
| 24 | `chat_client`, `chat_message`, `client_control` | The outgoing line. It follows the cut of `client_chat` out of `client_world`. | 17 to 11; new 7 | the tree of `client_control` holds `chat_message` and no `chat_client` | 7 |

Steps 1 to 4 are the hub steps, and each goes alone. Steps 5, 6 and 7 are independent of each
other and of the hub steps, except step 7 after step 3. The client group (8 to 12) and the GUI
group (13 to 21) touch different crates, except the assembly files `native` and `web`. Thus one
step of each group can run at the same time. `AGENTS.md` allows three open migrations. The
three are: the widget cut, the client cut and the GUI cut.

## Options not chosen

- **Keep the layout in the widget set.** Refused. The remainder then has 24 entries.
- **A crate for the scroll kernels apart from the other kernels.** Refused. No crate takes
  one of the two without the other.
- **A crate for `TooltipRequest` and `WidgetId` alone.** Refused. It is a crate for one
  helper. The two items are kernels, and `gui_primitives` takes the kernel crate.
- **The key and pointer vocabulary as a crate.** Refused. Each crate that takes
  `key_modifiers` without the edit box also takes `gui_menu`, so no witness exists.
- **Cut `client_gui` at each plugin.** Refused by the plugin rule of RFD 26.
- **Cut `chat_client` into the log and the input.** Refused. `client_world` and the chat
  screen take both, and the profile "Bot" refuses no cost of the input.
- **A cut of `item_tooltip`.** Refused. It has one user and no part with a refused cost.
- **A feature in a new client crate for the files of the feature `scene`.** Refused. A gated
  module is a blind spot of the lint. The feature of the program becomes an optional
  dependency on a crate.

## Open questions

1. `Widgets` in one file of about 1,570 lines, by reading C of RFD 14: is that the design?
   The other design makes each interaction a kernel that takes a view of the set, and it has
   no witness today.
   The three kernels with a command in `widget_kernel` are a first part of that design.
2. Is leaf rule 1 enough for `client_light`, `client_camera` and `client_capture`, which RFD
   26 does not name? Without them the program has 22 entries.
3. The names: `edit_box`, `widget_kernel`, `gui_geometry`, `gui_layout`, `gui_in_world`,
   `gui_slots`, `client_entity_view`. `AGENTS.md` keeps the prefix `mcrs_minecraft_` for
   each.
4. `crates/app/client` as a sub-group directory. Without it `crates/app` holds 15 members
   after the end of `client_gui`, which is the limit.
5. `font` at exactly 15 entries. If a placement fails, the candidate cut is the language
   (`language`, `language_error`) apart from the font. The author did not measure a witness.
6. `title.rs` of the client is in `client_terrain`, because it names `block_catalog`. RFD 26
   moves the panorama of `render` to `gui_render`. The RFD of `render` decides the home of
   this file.
7. `widget_kernel` has 17 entries when it takes the 16 files of the kernels. `round` has one
   caller, `tooltip_request`, and `widget_event` has one namer that takes it as a result,
   `slider`. `caption_layout` has two namers, `tab_bar` and `widget`, and the one in the kernels
   is `tab_bar`. The result is 15 entries. The commands of the three kernels keep the lint
   `shallow-module` quiet.

8. Closed by step 23. `Hover` of `gui_container` holds no creative type. It is generic over a
   part type `H`, and `ScreenInput` of `click_state` names it as `Part`. A screen builds
   `Hover::Screen` with `ScreenHover`: its part, its optional `ScreenTarget`, its entry index
   and the two gesture flags. `gui_creative` builds that value from `CreativeHit` in
   `creative_hover`, and it reads its own part back through `creative_part`. `gui_container`
   keeps `GridStacks` and reads the stack of a grid slot from it at the moment of the click.
   Each fact has one owner. The meaning of a creative hit is in `gui_creative`, and the
   resolved click is in `gui_container`. The files `creative_*` leave `menu_geometry`. `Grid`
   becomes public there, because `creative_geometry` builds the creative grids with it. The
   count of `creative_geometry` is 13: `lib`, 11 files `creative_*` and `visible_tabs`. The first
   count of 14 took 12 files with the prefix.

9. `loaded_creative_report` moves to `gui_creative` as it is. It ends when `creative_report` reads
   the embedded report and derives the resource with a `bevy` feature. That change is in a crate
   that step 19 does not touch. The author of step 17 of RFD 5 decides, and `gui_creative` then has
   12 entries.

10. The creative tests in `tests/it` drive the plugin in an `App` and read only public state and
    draw output. Two tests read a private function and a private method, `apply_search` and
    `draw_search`. They are an inline test module in `creative_search_edit`, which adds no entry,
    so `gui_creative` keeps 13 entries.

## What would reopen this

- A placement marked "to verify" fails, and a crate stays above 15 entries.
- `client_control` takes an item of `client_chat`. Then the witness of step 24 is gone, and `chat_client` goes to step 6 of RFD 26.
- A test of the creative screen needs a private item after its move.
- The settings as plugin fields need more than the nine namers of `config`.
- `gui_container` takes `gui_menu_draw` or `gui_creative` after its move. Then two witnesses
  of this RFD are false.

## Objections

The review pass of RFD 1 did not run. No objection is recorded.

## References

- RFD 5: Split the client GUI into crates by screen. `docs/rfd/0005-gui-crates.md`.
- RFD 14: The crate rule and the sub-group directories of a layer.
  `docs/rfd/0014-crate-rule-and-layer-groups.md`.
- RFD 26: The cut criteria for a crate that has no witness.
  `docs/rfd/0026-crate-cut-criteria.md`.
- `AGENTS.md`, sections "Layers", "ECS" and "Working discipline".
- `.agents/rules/rendering.md`.
- `crates/profiles.json` and the profile check of `xtask`.

## Status

2026-12-09: first text. The author measured the facts at commit `a8f72dfd5`. No determination
exists. The file lists come from a script over the `use` lines, and each placement is marked
"to verify". The author did not read `.agents/rules/rendering.md` against each move, and did
not build a crate.

2026-12-10: rulings of the lead for step 12.

1. `options_file` uses `write_atomic` of `mcrs_atomic_file`, and its copy of an atomic write
   goes. Its four systems and its task resource are a plugin of the application layer. They do
   not go below layer 5. The candidate home is a new crate `client_options_file` of the
   application layer. Its witness is the profile "Bot": a bot can take the crate without the
   program. When the stand-alone tree of the crate holds a cost that the profile refuses, the
   file stays in the program.
2. The level `Panic` of the light guard and of the chunk guard logs an error and requests
   `AppExit::error()`. The guard reports the fault as data. This change of behaviour is a
   `fix` commit before the move. When the thread of the hot clocks does not start, the client
   logs an error and runs without it.
3. The helpers of `test_support` return `Option` or `Result`, and the tests unwrap them. This
   change of the test fixtures is a `refactor` commit before the move.
4. `dev.rs` orders the scripted flight after the key reader of the program. The edge becomes a
   set type in `client_dev`. The program orders its key reader against that set under its
   feature `dev`.
5. The features `telemetry-tracy` and `test-support` gate optional dependencies. They move with
   their files.
