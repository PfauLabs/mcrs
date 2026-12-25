use crate::atlas_quad::{AtlasQuad, ClipVertex};
use crate::batch_glint::BatchGlint;
use crate::gui_batch::{GLINT_BIT, GUI_ATLAS_BIT, GuiBatch, GuiDraw, GuiDrawKind};
use bevy::math::{IRect, IVec2};
use bevy::prelude::*;
use mcrs_minecraft_font::{AtlasObject, Font, GlyphCache};
use mcrs_minecraft_gui_atlas::BLANK;
use mcrs_minecraft_gui_atlas::GuiAtlasLayout;
use mcrs_minecraft_gui_item_icon::ItemIcons;
use mcrs_minecraft_gui_item_icon::{CountLabel, Decorated};
use mcrs_minecraft_gui_scene::GuiBand;
use mcrs_minecraft_gui_scene::GuiLayer;
use mcrs_minecraft_gui_scene::GuiQuad;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_scene::SceneIcon;
use mcrs_minecraft_gui_scene::WHITE;
use mcrs_minecraft_gui_screen::GuiFade;
use mcrs_minecraft_gui_screen::ScreenStack;
use mcrs_minecraft_item_icon::{GuiVertex, IconLayer, IconMeshes, ItemIcon, Overlays};
use mcrs_minecraft_resource_set::atlas::ObjectSprites;
use mcrs_minecraft_resource_set::sprite_image::rgba;

fn push_polygon(vertices: &mut Vec<GuiVertex>, poly: &[ClipVertex], sprite: u32) {
    let Some((&first, rest)) = poly.split_first() else {
        return;
    };
    let to_vertex = |v: ClipVertex| GuiVertex {
        pos: [v.pos.x, v.pos.y, 0.0],
        uv: v.uv,
        color: rgba(v.argb()),
        sprite,
    };
    let first = to_vertex(first);
    for pair in rest.windows(2) {
        if let [p0, p1] = *pair {
            vertices.extend([first, to_vertex(p0), to_vertex(p1)]);
        }
    }
}

fn push_triangles(vertices: &mut Vec<GuiVertex>, [a, b, c, d]: [GuiVertex; 4]) {
    vertices.extend([a, b, c, a, c, d]);
}

pub(crate) fn build_gui_batch(
    layers: Query<(Entity, &GuiLayer, Option<&ChildOf>)>,
    stack: Option<Res<ScreenStack>>,
    size: Res<GuiSize>,
    atlas: Option<Res<GuiAtlasLayout>>,
    font: Option<Res<Font>>,
    icons: ItemIcons,
    fade: Res<GuiFade>,
    mut objects: Option<ResMut<ObjectSprites>>,
    mut cache: ResMut<GlyphCache>,
    mut batch: ResMut<GuiBatch>,
    mut glint: ResMut<BatchGlint>,
    mut clips: Local<Vec<IRect>>,
    mut decorations_buffer: Local<Vec<GuiQuad>>,
    mut order: Local<Vec<LayerSlot>>,
) {
    let batch = &mut *batch;
    cache.begin_frame();
    clips.clear();
    batch.vertices.clear();
    batch.draws.clear();
    batch.scale = size.scale;
    let (Some(atlas), Some(font)) = (atlas.as_deref(), font.as_deref()) else {
        glint.set_if_neq(BatchGlint { has_glint: false });
        return;
    };
    let blank = atlas.uv(atlas.region(BLANK));
    order.clear();
    let stack = stack.as_deref();
    order.extend(
        layers
            .iter()
            .filter_map(|(entity, layer, parent)| layer_slot(entity, layer, parent, stack)),
    );
    order.sort_unstable();
    let mut emitter = BatchEmitter {
        batch,
        clips: &mut clips,
        cache: &mut cache,
        objects: objects
            .as_mut()
            .map(DetectChangesMut::bypass_change_detection),
        atlas,
        blank,
        meshes: icons.meshes(),
        fade: *fade,
        flat_start: None,
        has_glint: false,
    };
    for slot in &order {
        let Ok((_, layer, _)) = layers.get(slot.entity) else {
            continue;
        };
        for (quad, icon) in layer.drawn() {
            let object = match quad {
                GuiQuad::ObjectGlyph { index, .. } => layer.object(index),
                _ => None,
            };
            emitter.emit(quad, icon, object);
            let GuiQuad::Icon { origin, .. } = quad else {
                continue;
            };
            let Some(entry) = icon else {
                continue;
            };
            let count = match entry.overlays {
                Overlays::Stack => CountLabel::Plain(entry.overlay.count),
                Overlays::Capped => CountLabel::Capped(entry.overlay.count),
                _ => continue,
            };
            let decorated = Decorated {
                count,
                damage: entry.overlay.durability,
            };
            decorations_buffer.clear();
            decorated.draw(origin, font, &mut *decorations_buffer);
            for &decoration in &decorations_buffer {
                emitter.emit(decoration, None, None);
            }
        }
    }
    emitter.finish();
    let has_glint = emitter.has_glint;
    glint.set_if_neq(BatchGlint { has_glint });
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LayerSlot {
    band: GuiBand,
    depth: usize,
    part: u8,
    entity: Entity,
}

fn layer_slot(
    entity: Entity,
    layer: &GuiLayer,
    parent: Option<&ChildOf>,
    stack: Option<&ScreenStack>,
) -> Option<LayerSlot> {
    let depth = match layer.band {
        GuiBand::Hud | GuiBand::Overlay => 0,
        GuiBand::Screen => screen_depth(entity, parent, stack)?,
    };
    Some(LayerSlot {
        band: layer.band,
        depth,
        part: layer.part,
        entity,
    })
}

fn screen_depth(
    entity: Entity,
    parent: Option<&ChildOf>,
    stack: Option<&ScreenStack>,
) -> Option<usize> {
    let Some(stack) = stack else {
        return Some(0);
    };
    let candidates = [Some(entity), parent.map(ChildOf::parent)];
    let Some(screen) = candidates
        .into_iter()
        .flatten()
        .find(|&candidate| stack.index_of(candidate).is_some())
    else {
        return Some(0);
    };
    if stack.top() == Some(screen) {
        stack.index_of(screen)
    } else {
        None
    }
}

fn apply_fade(fade: GuiFade, quad: &mut GuiQuad) {
    if fade.alpha() >= 255 {
        return;
    }
    let alpha = fade.alpha();
    let scale = |color: &mut u32| {
        let faded = (*color >> 24) * alpha / 255;
        *color = (*color & 0x00FF_FFFF) | (faded << 24);
    };
    match quad {
        GuiQuad::Sprite { color, .. }
        | GuiQuad::Fill { color, .. }
        | GuiQuad::Texels { color, .. }
        | GuiQuad::Glyph { color, .. }
        | GuiQuad::ObjectGlyph { color, .. } => scale(color),
        GuiQuad::FillGradient { top, bottom, .. } => {
            scale(top);
            scale(bottom);
        }
        GuiQuad::Icon { .. }
        | GuiQuad::Figure { .. }
        | GuiQuad::Highlight { .. }
        | GuiQuad::InvertedSprite { .. }
        | GuiQuad::Clip { .. }
        | GuiQuad::EndClip => {}
    }
}

struct BatchEmitter<'a> {
    batch: &'a mut GuiBatch,
    clips: &'a mut Vec<IRect>,
    cache: &'a mut GlyphCache,
    objects: Option<&'a mut ObjectSprites>,
    atlas: &'a GuiAtlasLayout,
    blank: [[f32; 2]; 4],
    meshes: Option<&'a IconMeshes>,
    fade: GuiFade,
    flat_start: Option<u32>,
    has_glint: bool,
}

impl BatchEmitter<'_> {
    fn finish(&mut self) {
        let end = self.batch.vertices.len() as u32;
        close_flat(&mut self.flat_start, end, &mut self.batch.draws);
    }

    fn emit_object_glyph(
        &mut self,
        pen: Vec2,
        color: u32,
        scale: f32,
        object: Option<&AtlasObject>,
    ) {
        let Some(sprite_id) = object.and_then(|object| {
            self.objects
                .as_deref_mut()?
                .resolve_or_queue(object.atlas.as_location(), object.sprite.as_location())
        }) else {
            return;
        };
        let vertices = &mut self.batch.vertices;
        if self.flat_start.is_none() {
            self.flat_start = Some(vertices.len() as u32);
        }
        let flat = AtlasQuad::from_rect(
            Rect::new(
                pen.x,
                pen.y - scale,
                pen.x + 8.0 * scale,
                pen.y + 7.0 * scale,
            ),
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            [color; 4],
        );
        push_polygon(
            vertices,
            flat.clip(self.clips.last().copied()).as_slice(),
            u32::from(sprite_id),
        );
    }

    fn push_flat(&mut self, quad: GuiQuad) {
        push_flat_quad(
            &mut self.batch.vertices,
            self.atlas,
            self.blank,
            self.cache,
            quad,
            self.clips.last().copied(),
        );
    }

    fn emit(&mut self, mut quad: GuiQuad, icon: Option<&SceneIcon>, object: Option<&AtlasObject>) {
        apply_fade(self.fade, &mut quad);
        match quad {
            GuiQuad::Icon { origin, .. } => {
                let end = self.batch.vertices.len() as u32;
                close_flat(&mut self.flat_start, end, &mut self.batch.draws);
                let (Some(entry), Some(meshes)) = (icon, self.meshes) else {
                    return;
                };
                self.has_glint |= entry.icon.foil();
                push_icon(&mut self.batch.vertices, &entry.icon, meshes, origin);
                push_item_draw(end, &self.batch.vertices, &mut self.batch.draws);
            }
            GuiQuad::Highlight { rect, invert } => {
                let end = self.batch.vertices.len() as u32;
                close_flat(&mut self.flat_start, end, &mut self.batch.draws);
                self.push_flat(GuiQuad::Fill { rect, color: WHITE });
                let range = end..self.batch.vertices.len() as u32;
                if range.is_empty() {
                    return;
                }
                if invert {
                    self.batch.draws.push(GuiDraw {
                        range: range.clone(),
                        kind: GuiDrawKind::InvertRedGreen,
                    });
                }
                self.batch.draws.push(GuiDraw {
                    range,
                    kind: GuiDrawKind::FullBlue,
                });
            }
            GuiQuad::InvertedSprite { rect, region } => {
                let end = self.batch.vertices.len() as u32;
                close_flat(&mut self.flat_start, end, &mut self.batch.draws);
                self.push_flat(GuiQuad::Sprite {
                    rect,
                    region,
                    color: WHITE,
                });
                let range = end..self.batch.vertices.len() as u32;
                if !range.is_empty() {
                    self.batch.draws.push(GuiDraw {
                        range,
                        kind: GuiDrawKind::Invert,
                    });
                }
            }
            GuiQuad::Clip { rect } => {
                let inner = self
                    .clips
                    .last()
                    .map_or(rect, |outer| outer.intersect(rect));
                self.clips.push(inner);
            }
            GuiQuad::EndClip => {
                self.clips.pop();
            }
            GuiQuad::Figure { rect } => {
                let rect = self.clips.last().map_or(rect, |clip| clip.intersect(rect));
                if rect.is_empty() {
                    return;
                }
                let end = self.batch.vertices.len() as u32;
                close_flat(&mut self.flat_start, end, &mut self.batch.draws);
                self.batch.draws.push(GuiDraw {
                    range: end..end,
                    kind: GuiDrawKind::Figure { rect },
                });
            }
            GuiQuad::ObjectGlyph {
                pen, color, scale, ..
            } => self.emit_object_glyph(pen, color, scale, object),
            flat => {
                if self.flat_start.is_none() {
                    self.flat_start = Some(self.batch.vertices.len() as u32);
                }
                self.push_flat(flat);
            }
        }
    }
}

fn close_flat(start: &mut Option<u32>, end: u32, draws: &mut Vec<GuiDraw>) {
    if let Some(begin) = start.take()
        && begin != end
    {
        draws.push(GuiDraw {
            range: begin..end,
            kind: GuiDrawKind::Flat,
        });
    }
}

fn push_item_draw(start: u32, vertices: &[GuiVertex], draws: &mut Vec<GuiDraw>) {
    let after = vertices.len() as u32;
    if after != start {
        draws.push(GuiDraw {
            range: start..after,
            kind: GuiDrawKind::Item,
        });
    }
}

fn push_icon(vertices: &mut Vec<GuiVertex>, icon: &ItemIcon, meshes: &IconMeshes, origin: IVec2) {
    let glint = if icon.foil() { GLINT_BIT } else { 0 };
    for IconLayer { model, tints } in icon.layers() {
        for quad in meshes.get(*model).into_iter().flatten() {
            push_item_quad(vertices, &quad.tinted(tints), origin, glint);
        }
    }
}

pub(crate) fn push_item_quad(
    vertices: &mut Vec<GuiVertex>,
    quad: &[GuiVertex; 4],
    origin: IVec2,
    glint: u32,
) {
    let shifted = |v: &GuiVertex| GuiVertex {
        pos: [
            v.pos[0] + origin.x as f32,
            v.pos[1] + origin.y as f32,
            v.pos[2],
        ],
        sprite: v.sprite | glint,
        ..*v
    };
    let [a, b, c, d] = quad.each_ref().map(shifted);
    push_triangles(vertices, [a, b, c, d]);
}

pub(crate) fn push_flat_quad(
    vertices: &mut Vec<GuiVertex>,
    atlas: &GuiAtlasLayout,
    blank: [[f32; 2]; 4],
    cache: &mut GlyphCache,
    quad: GuiQuad,
    clip: Option<IRect>,
) {
    let flat = match quad {
        GuiQuad::Sprite {
            rect,
            region,
            color,
        } => AtlasQuad::from_rect(rect.as_rect(), atlas.uv(atlas.region(region)), [color; 4]),
        GuiQuad::Fill { rect, color } => AtlasQuad::from_rect(rect.as_rect(), blank, [color; 4]),
        GuiQuad::Texels {
            rect,
            texels,
            color,
        } => AtlasQuad::from_rect(rect.as_rect(), atlas.texel_uv(texels), [color; 4]),
        GuiQuad::FillGradient { rect, top, bottom } => {
            AtlasQuad::from_rect(rect.as_rect(), blank, [top, top, bottom, bottom])
        }
        GuiQuad::Glyph {
            pen,
            glyph,
            image,
            color,
            style,
            scale,
        } => {
            let Some(texels) = atlas.glyph_texels(image.source, glyph, cache) else {
                return;
            };
            AtlasQuad {
                corners: image
                    .corners(Vec2::ZERO, style)
                    .map(|corner| pen + corner * scale),
                uv: atlas.texel_uv(texels),
                colors: [color; 4],
            }
        }
        GuiQuad::Icon { .. }
        | GuiQuad::ObjectGlyph { .. }
        | GuiQuad::Highlight { .. }
        | GuiQuad::InvertedSprite { .. }
        | GuiQuad::Clip { .. }
        | GuiQuad::EndClip
        | GuiQuad::Figure { .. } => return,
    };
    push_polygon(vertices, flat.clip(clip).as_slice(), GUI_ATLAS_BIT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use mcrs_minecraft_gui_scene::{inverted_sprite, sprite};
    use mcrs_minecraft_item_icon::{IconSources, resolve};
    use mcrs_minecraft_item_model::item_model_asset::DisplayContext;
    use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
    use mcrs_minecraft_item_shape::NameLookup;
    use mcrs_minecraft_item_shape::NameTable;
    use mcrs_minecraft_item_stack::ItemStack;
    use mcrs_minecraft_item_stack::{Count, Kind};
    use mcrs_minecraft_item_table::StackWithTable;
    use mcrs_minecraft_resource::ResourceLocation;
    use std::ops::Range;

    use mcrs_minecraft_gui_fixtures::gui_test_assets::{ATLAS, MODELS, TABLE, corpus_font};
    use mcrs_minecraft_gui_screen::GuiScreenPlugin;
    use mcrs_minecraft_gui_screen::ScreenEntry;
    use mcrs_minecraft_item_icon::StackOverlay;

    fn insert_batch_inputs(world: &mut World) {
        world.insert_resource(GuiSize::default());
        world.insert_resource(ATLAS.layout.clone());
        world.insert_resource(corpus_font().clone());
        world.init_resource::<GuiFade>();
        world.init_resource::<GlyphCache>();
        world.init_resource::<GuiBatch>();
        world.init_resource::<BatchGlint>();
    }

    #[derive(Clone, Copy)]
    enum Owner {
        Startup,
        Screen(usize),
        ChildOf(usize),
    }

    struct Layer {
        band: GuiBand,
        part: u8,
        owner: Owner,
        x: i32,
    }

    struct Case<'a> {
        name: &'a str,
        layers: &'a [Layer],
        drawn: &'a [i32],
    }

    const fn layer(band: GuiBand, part: u8, owner: Owner, x: i32) -> Layer {
        Layer {
            band,
            part,
            owner,
            x,
        }
    }

    #[test]
    fn the_batch_takes_the_top_screen_and_sorts_by_band_depth_and_part() {
        use GuiBand::{Hud, Overlay, Screen};
        let cases = [
            Case {
                name: "a screen below the top is skipped and a startup screen layer stays at depth 0",
                layers: &[
                    layer(Overlay, 0, Owner::Startup, 4),
                    layer(Screen, 0, Owner::Screen(1), 3),
                    layer(Screen, 0, Owner::Screen(0), 2),
                    layer(Screen, 3, Owner::Startup, 5),
                    layer(Hud, 0, Owner::Startup, 1),
                ],
                drawn: &[1, 5, 3, 4],
            },
            Case {
                name: "a child part of the top screen sorts by its part",
                layers: &[
                    layer(Overlay, 1, Owner::Startup, 9),
                    layer(Screen, 1, Owner::Screen(1), 6),
                    layer(Screen, 0, Owner::ChildOf(0), 8),
                    layer(Overlay, 0, Owner::Startup, 10),
                    layer(Screen, 0, Owner::ChildOf(1), 7),
                ],
                drawn: &[7, 6, 10, 9],
            },
        ];
        for Case {
            name,
            layers,
            drawn,
        } in cases
        {
            let mut app = App::new();
            app.add_plugins(GuiScreenPlugin);
            let world = app.world_mut();
            let screens = [
                world.spawn(ScreenEntry::default()).id(),
                world.spawn(ScreenEntry::default()).id(),
            ];
            for spec in layers {
                let mut gui_layer = GuiLayer::new(spec.band, spec.part);
                gui_layer.push(GuiQuad::Fill {
                    rect: IRect::new(spec.x, 0, spec.x + 1, 1),
                    color: WHITE,
                });
                match spec.owner {
                    Owner::Startup => {
                        world.spawn(gui_layer);
                    }
                    Owner::Screen(index) => {
                        world.entity_mut(screens[index]).insert(gui_layer);
                    }
                    Owner::ChildOf(index) => {
                        world.spawn((gui_layer, ChildOf(screens[index])));
                    }
                }
            }
            insert_batch_inputs(world);
            world.run_system_once(build_gui_batch).unwrap();
            let left_edges: Vec<i32> = world
                .resource::<GuiBatch>()
                .vertices
                .iter()
                .step_by(6)
                .map(|vertex| vertex.pos[0] as i32)
                .collect();
            assert_eq!(left_edges, drawn, "{name}");
        }
    }

    #[test]
    fn a_stack_overlay_draws_the_count_beside_an_icon() {
        let location = ResourceLocation::read("minecraft:stone").unwrap();
        let kind = Kind(TABLE.id(NameTable::Item, location).unwrap());
        let stack = ItemStack::new(kind, Count::new(17).unwrap());
        let view = StackWithTable::new(&stack, &*TABLE);
        let sources = IconSources {
            models: &MODELS,
            registries: None,
            links: None,
        };
        let icon = resolve(view, &sources, &ItemModelContext::new(DisplayContext::Gui));
        for (overlays, glyph_vertices) in [(Overlays::Stack, 24), (Overlays::None, 0)] {
            let mut layer = GuiLayer::new(GuiBand::Hud, 0);
            ItemIcons::draw_icon(
                &mut layer,
                IVec2::ZERO,
                icon,
                StackOverlay::of(view),
                overlays,
            );
            let mut world = World::new();
            world.spawn(layer);
            insert_batch_inputs(&mut world);
            world.run_system_once(build_gui_batch).unwrap();
            let batch = world.resource::<GuiBatch>();
            let flat: usize = batch
                .draws
                .iter()
                .filter(|draw| draw.kind == GuiDrawKind::Flat)
                .map(|draw| draw.range.len())
                .sum();
            assert_eq!(
                flat, glyph_vertices,
                "{overlays:?}: two digits with their shadows, two triangles each"
            );
        }
    }

    #[test]
    fn an_inverted_sprite_draws_alone_in_its_place_between_flat_quads() {
        let mut layer = GuiLayer::new(GuiBand::Hud, 0);
        let size = IVec2::splat(15);
        layer.push(sprite(IVec2::ZERO, size, "hud/hotbar"));
        layer.push(inverted_sprite(IVec2::ONE, size, "hud/crosshair"));
        layer.push(inverted_sprite(IVec2::ONE, size, "hud/crosshair"));
        layer.push(sprite(IVec2::ZERO, size, "hud/hotbar"));
        let mut world = World::new();
        world.spawn(layer);
        insert_batch_inputs(&mut world);
        world.run_system_once(build_gui_batch).unwrap();
        let draws: Vec<(GuiDrawKind, Range<u32>)> = world
            .resource::<GuiBatch>()
            .draws
            .iter()
            .map(|draw| (draw.kind, draw.range.clone()))
            .collect();
        assert_eq!(
            draws,
            [
                (GuiDrawKind::Flat, 0..6),
                (GuiDrawKind::Invert, 6..12),
                (GuiDrawKind::Invert, 12..18),
                (GuiDrawKind::Flat, 18..24),
            ]
        );
    }

    #[test]
    fn an_italic_glyph_draws_its_sheared_corners() {
        let font = corpus_font();
        let image = font.glyph('A').image.unwrap();
        let pen = Vec2::new(10.0, 20.0);
        let style = mcrs_minecraft_font::GlyphStyle {
            slant: mcrs_minecraft_font::Slant::Italic,
            ..default()
        };
        let mut layer = GuiLayer::new(GuiBand::Hud, 0);
        layer.push(GuiQuad::Glyph {
            pen,
            glyph: 'A',
            image,
            color: WHITE,
            style,
            scale: 1.0,
        });
        let mut world = World::new();
        world.spawn(layer);
        insert_batch_inputs(&mut world);
        world.run_system_once(build_gui_batch).unwrap();
        let positions: Vec<Vec2> = world
            .resource::<GuiBatch>()
            .vertices
            .iter()
            .map(|vertex| Vec2::new(vertex.pos[0], vertex.pos[1]))
            .collect();
        let [a, b, c, d] = image.corners(pen, style);
        assert_eq!(positions, [a, b, c, a, c, d]);
    }

    fn object_quad([x0, y0, x1, y1]: [f32; 4], u0: f32, color: u32, sprite: u32) -> [GuiVertex; 6] {
        let v = |x, y, u, vv| GuiVertex {
            pos: [x, y, 0.0],
            uv: [u, vv],
            color: rgba(color),
            sprite,
        };
        let [a, b, c, d] = [
            v(x0, y0, u0, 0.0),
            v(x1, y0, 1.0, 0.0),
            v(x1, y1, 1.0, 1.0),
            v(x0, y1, u0, 1.0),
        ];
        [a, b, c, a, c, d]
    }

    #[test]
    fn an_object_glyph_queues_without_marking_changed_then_draws_faded_and_clipped() {
        use mcrs_minecraft_font::{Span, Weight};
        use mcrs_minecraft_gui_primitives::{Shadow, draw_text};
        use mcrs_minecraft_gui_scene::QuadSink;
        use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf, rl};

        let [blocks, stone, items, diamond] = [
            rl!("minecraft:blocks"),
            rl!("minecraft:block/stone"),
            rl!("minecraft:items"),
            rl!("minecraft:item/diamond"),
        ]
        .map(ResourceLocation::to_buf);
        let obj = |atlas: &ResourceLocationBuf, sprite: &ResourceLocationBuf, color| Span {
            object: Some(AtlasObject {
                atlas: atlas.clone(),
                sprite: sprite.clone(),
            }),
            ..Span::new("\u{fffc}", color)
        };
        let mut layer = GuiLayer::new(GuiBand::Hud, 0);
        let mut sink = layer.redraw();
        sink.push(GuiQuad::Clip {
            rect: IRect::new(12, 0, 40, 30),
        });
        draw_text(
            corpus_font(),
            IVec2::new(10, 20),
            &[
                obj(&blocks, &stone, 0xFFFF_8040),
                Span::new("A", 0xFFFF_FFFF),
                obj(&items, &diamond, 0xFF80_FF40),
            ],
            Shadow::Drawn,
            &mut sink,
        );
        sink.push(GuiQuad::EndClip);

        let mut world = World::new();
        world.spawn(layer);
        insert_batch_inputs(&mut world);
        world.insert_resource(ObjectSprites::default());
        world.clear_trackers();
        world.run_system_once(build_gui_batch).unwrap();
        assert!(!world.resource_ref::<ObjectSprites>().is_changed());
        let batch = world.resource::<GuiBatch>();
        assert_eq!(
            batch.draws,
            [GuiDraw {
                kind: GuiDrawKind::Flat,
                range: 0..12,
            }]
        );
        assert!(batch.vertices.iter().all(|v| v.sprite == GUI_ATLAS_BIT));

        let mut pending = Vec::new();
        world
            .resource_mut::<ObjectSprites>()
            .bypass_change_detection()
            .drain_pending(&mut pending);
        assert_eq!(
            pending,
            [
                (blocks.clone(), stone.clone()),
                (items.clone(), diamond.clone()),
            ]
        );

        let mut objects = world.resource_mut::<ObjectSprites>();
        objects.insert(blocks, stone, 42);
        objects.insert(items, diamond, 77);
        assert!(world.resource_ref::<ObjectSprites>().is_changed());

        *world.resource_mut::<GuiFade>() = GuiFade::new(128);
        world.run_system_once(build_gui_batch).unwrap();
        let batch = world.resource::<GuiBatch>();
        assert_eq!(
            batch.draws,
            [GuiDraw {
                kind: GuiDrawKind::Flat,
                range: 0..36,
            }]
        );
        assert_eq!(
            &batch.vertices[0..12],
            [
                object_quad([12.0, 20.0, 19.0, 28.0], 0.125, 0x803F_2010, 42),
                object_quad([12.0, 19.0, 18.0, 27.0], 0.25, 0x80FF_8040, 42),
            ]
            .concat()
        );
        assert!(
            batch.vertices[12..24]
                .iter()
                .all(|v| v.sprite == GUI_ATLAS_BIT)
        );
        let dx = 18.0 + corpus_font().advance('A', Weight::Regular);
        assert_eq!(
            &batch.vertices[24..36],
            [
                object_quad([dx + 1.0, 20.0, dx + 9.0, 28.0], 0.0, 0x8020_3F10, 77),
                object_quad([dx, 19.0, dx + 8.0, 27.0], 0.0, 0x8080_FF40, 77),
            ]
            .concat()
        );
    }
}
