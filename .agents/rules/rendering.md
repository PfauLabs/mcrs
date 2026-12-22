---
paths:
  - "crates/render/world/mcrs_minecraft_render/**"
  - "crates/render/world/mcrs_minecraft_render_controller/**"
  - "crates/render/world/mcrs_minecraft_render_format/**"
  - "crates/render/world/mcrs_minecraft_render_frame/**"
  - "crates/render/world/mcrs_minecraft_render_layout/**"
  - "crates/render/world/mcrs_minecraft_render_deferred/**"
  - "crates/render/world/mcrs_minecraft_render_sprites/**"
  - "crates/render/world/mcrs_minecraft_render_terrain/**"
  - "crates/render/gui/mcrs_minecraft_render_panorama/**"
  - "tools/fixtures/mcrs_minecraft_render_fixtures/**"
  - "crates/render/world/mcrs_minecraft_render_probe/**"
  - "crates/render/entity/mcrs_minecraft_entity_gpu/**"
  - "crates/render/entity/mcrs_minecraft_entity_render/**"
  - "crates/render/shader/mcrs_minecraft_light_render/**"
  - "crates/render/mesh/mcrs_minecraft_mesh/**"
  - "crates/render/mesh/mcrs_minecraft_mesh_block/**"
  - "crates/render/mesh/mcrs_minecraft_mesh_format/**"
  - "crates/render/model/mcrs_minecraft_block_model/**"
  - "crates/render/model/mcrs_minecraft_resource_set/**"
  - "crates/render/model/mcrs_minecraft_item_model/**"
  - "crates/app/mcrs_minecraft_client/**"
  - "crates/app/client/mcrs_minecraft_client_capture/**"
  - "crates/app/client/mcrs_minecraft_client_dev/**"
  - "crates/app/client/mcrs_minecraft_client_entity_view/**"
  - "crates/app/client/mcrs_minecraft_client_scene_capture/**"
  - "crates/render/gui/mcrs_minecraft_gui_menu/**"
  - "crates/render/gui/mcrs_minecraft_gui_menu_draw/**"
  - "crates/app/gui/mcrs_minecraft_gui_slots/**"
  - "crates/app/gui/mcrs_minecraft_gui_hud/**"
  - "crates/app/gui/mcrs_minecraft_gui_chat/**"
  - "crates/app/gui/mcrs_minecraft_gui_container/**"
  - "crates/app/gui/mcrs_minecraft_gui_creative/**"
  - "crates/app/gui/mcrs_minecraft_gui_in_world/**"
  - "crates/app/gui/mcrs_minecraft_gui_options/**"
  - "crates/app/gui/mcrs_minecraft_gui_session/**"
  - "crates/app/gui/mcrs_minecraft_gui_worlds/**"
  - "crates/base/math/mcrs_molang_gpu/**"
---

# Rendering: what the CPU does, what the GPU does

- **Evaluate environment attributes on the CPU.** It is on the order of a hundred scalar
  operations once per frame. On the GPU the same work runs per fragment, millions of times, for
  values constant across the whole draw.
- **Split the result in two.** Everything constant while the player stays in one dimension is
  baked into the shader as constants; everything that varies with time, camera or weather goes
  into one uniform written once per frame.
- **Specialize pipelines, do not branch at runtime.** The specialization key is
  `dimension_type.skybox` plus the enabled effects. With `skybox: none` a dimension has no sun,
  moon, stars or clouds, so those draws stop existing at pipeline build time. Recompiling on a
  dimension change is fine; shaders load dynamically.
- **Do not bake time-varying values.** `sky_color` changes every tick; baking it would mean
  rebuilding pipelines twenty times a second for no gain.
- Field names are not looked up by string id during a frame.
- **Frame budget ceilings.** Main world 0.15 ms, extract 0.10 ms, prepare and queue 0.15 ms,
  encode and submit 0.10 ms, GPU cull 0.05 ms, GPU terrain 0.65 ms, GPU sky pass 0.10 ms.
- **Sample the view depth through a nearest sampler, never load it.** GLSL ES holds a depth
  texture incomplete unless its filters are nearest, and a load from it reads zero.
- **Never evaluate a derivative such as `fwidth` behind a short-circuit.** WebGPU uniformity
  analysis rejects it and the whole module fails to validate.
- **The tint window wraps around the world.** A column lands at its position modulo the window
  and the sampler repeats. The window must exceed the view width.
- **One GPU record has one budget.** Do not split it by the kind of value.
- **A rule about a value of a record applies to every kind of value in that record.** A guard for
  one kind only, such as the script variables, leaves the same defect in the other kinds.
