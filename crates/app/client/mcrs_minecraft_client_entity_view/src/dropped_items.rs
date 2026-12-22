use std::collections::HashMap;
use std::f32::consts::TAU;

use bevy::prelude::*;
use glam::{DVec3, Mat3, Vec3};
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_entity::{ItemEntityStack, PickupCollector, PickupFlight};
use mcrs_minecraft_client_player::PreviousPosition;
use mcrs_minecraft_client_session::{LocalPlayer, SessionSet, session_boundary};
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_view::EntitySlotSystems;
use mcrs_minecraft_entity_visual::{ClientEntity, Motion, TickRun};
use mcrs_minecraft_entity_visual_frame::{EntityLight, EntityLightSystems};
use mcrs_minecraft_item_icon::{IconLayer, IconSources, ItemIcon, resolve};
use mcrs_minecraft_item_model::case_links::CaseLinks;
use mcrs_minecraft_item_model::item_model_asset::DisplayContext as ItemDisplayContext;
use mcrs_minecraft_item_model::item_model_bake::ItemModels;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_model::model_id::ModelId;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_model_file::model_file::DisplayContext;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_render::world_items::{
    WorldItemBatch, WorldItemInstance, WorldItemMeshVertex, WorldItems,
};
use mcrs_minecraft_server_ticking::ServerTicking;
use mcrs_voxel::BlockPos;

const _: () = assert!(IconLayer::MAX_TINTS == 4);
const UNTINTED_SLOT: u32 = 0xFF;

pub(crate) struct DroppedItemsPlugin;

impl Plugin for DroppedItemsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DroppedItemCache>()
            .add_systems(
                Update,
                clear_dropped_items
                    .in_set(SessionSet::Clear)
                    .run_if(session_boundary),
            )
            .add_systems(
                PostUpdate,
                (
                    update_dropped_item_cache.run_if(
                        resource_exists::<ItemModels>
                            .and_then(resource_exists::<ItemTable>)
                            .and_then(resource_exists::<CurrentRegistries>)
                            .and_then(dropped_item_cache_dirty),
                    ),
                    sync_world_items
                        .after(update_dropped_item_cache)
                        .after(EntityLightSystems)
                        .after(EntitySlotSystems)
                        .run_if(resource_exists::<WorldItems>),
                ),
            );
    }
}

#[derive(Clone, Copy, Debug)]
struct MeshSpan {
    first_vertex: u32,
    vertex_count: u32,
    min_y: f32,
    min_z: f32,
    max_z: f32,
}

#[derive(Clone, Copy, Debug)]
struct CachedDroppedItem {
    icon: ItemIcon,
    lift: f32,
    z_size: f32,
    copies: u8,
}

#[derive(Resource, Default)]
struct DroppedItemCache {
    entries: HashMap<Entity, CachedDroppedItem>,
    mesh_spans: HashMap<ModelId, MeshSpan>,
    mesh_vertices: Vec<WorldItemMeshVertex>,
    mesh_revision: u64,
}

#[derive(Clone, Copy)]
struct InstanceOrder {
    first_vertex: u32,
    vertex_count: u32,
    raw_index: u32,
}

#[derive(Default)]
struct SyncScratch {
    raw_instances: Vec<WorldItemInstance>,
    order: Vec<InstanceOrder>,
    sorted_instances: Vec<WorldItemInstance>,
    batches: Vec<WorldItemBatch>,
    synced_revisions: Option<(u64, u64)>,
}

fn clear_dropped_items(
    mut cache: ResMut<DroppedItemCache>,
    world_items: Option<ResMut<WorldItems>>,
) {
    cache.entries.clear();
    cache.mesh_spans.clear();
    if !cache.mesh_vertices.is_empty() {
        cache.mesh_vertices.clear();
        cache.mesh_revision = cache.mesh_revision.wrapping_add(1);
    }
    if let Some(mut world_items) = world_items {
        world_items.clear();
        world_items.replace_meshes(&[]);
    }
}

fn bob_offset(network_id: i32) -> f32 {
    let mut hash = (network_id as u32).wrapping_mul(0x9E37_79B1);
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85EB_CA6B);
    (hash as f32 / u32::MAX as f32) * TAU
}

fn cluster_count(stack_count: u8) -> u8 {
    match stack_count {
        0 => 0,
        1 => 1,
        2..=16 => 2,
        17..=32 => 3,
        33..=48 => 4,
        _ => 5,
    }
}

fn copy_offset(network_id: i32, copy: u8, copies: u8, flat: bool, spread_z: f32) -> Vec3 {
    if copy == 0 {
        return if flat && copies > 1 {
            Vec3::new(0.0, 0.0, -spread_z * f32::from(copies - 1) * 0.5)
        } else {
            Vec3::ZERO
        };
    }
    let mut hash = (network_id as u32)
        .wrapping_add(u32::from(copy).wrapping_mul(0x9E37_79B9))
        .wrapping_mul(0x27D4_EB2D);
    let mut next = || {
        hash ^= hash >> 15;
        hash = hash.wrapping_mul(0x85EB_CA6B);
        (hash as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    if flat {
        Vec3::new(
            next() * 0.075,
            next() * 0.075,
            spread_z * (f32::from(copy) - f32::from(copies - 1) * 0.5),
        )
    } else {
        Vec3::new(next() * 0.15, next() * 0.15, next() * 0.15)
    }
}

fn rotate_y_vec3(v: Vec3, cos_y: f32, sin_y: f32) -> Vec3 {
    Vec3::new(v.x * cos_y + v.z * sin_y, v.y, -v.x * sin_y + v.z * cos_y)
}

fn ensure_model_mesh(
    cache: &mut DroppedItemCache,
    model_id: ModelId,
    item_models: &ItemModels,
) -> Option<MeshSpan> {
    if let Some(&span) = cache.mesh_spans.get(&model_id) {
        return Some(span);
    }
    let baked = item_models.model(model_id)?;
    let display = baked.display_matrix(DisplayContext::Ground);
    let normal_matrix = Mat3::from_mat4(display).inverse().transpose();
    let first_vertex = u32::try_from(cache.mesh_vertices.len()).ok()?;
    let mut min_y = f32::INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    for quad in &baked.quads {
        let normal = (normal_matrix * quad.normal)
            .normalize_or(quad.normal)
            .to_array();
        let tint_slot = quad
            .tint
            .filter(|&index| (index as usize) < IconLayer::MAX_TINTS)
            .unwrap_or(UNTINTED_SLOT);
        let sprite_tint = u32::from(quad.sprite) | (tint_slot << 16);
        let vertex = |pos: Vec3, uv: [f32; 2]| WorldItemMeshVertex {
            position: pos.to_array(),
            normal,
            uv,
            sprite_tint,
        };
        let [p0, p1, p2, p3] = quad.positions.map(|pos| display.transform_point3(pos));
        for p in [p0, p1, p2, p3] {
            min_y = min_y.min(p.y);
            min_z = min_z.min(p.z);
            max_z = max_z.max(p.z);
        }
        let [uv0, uv1, uv2, uv3] = quad.uvs;
        let [a, b, c, d] = [
            vertex(p0, uv0),
            vertex(p1, uv1),
            vertex(p2, uv2),
            vertex(p3, uv3),
        ];
        cache.mesh_vertices.extend([a, b, c, a, c, d]);
    }
    let vertex_count = u32::try_from(cache.mesh_vertices.len())
        .ok()?
        .checked_sub(first_vertex)?;
    let span = MeshSpan {
        first_vertex,
        vertex_count,
        min_y,
        min_z,
        max_z,
    };
    cache.mesh_spans.insert(model_id, span);
    cache.mesh_revision = cache.mesh_revision.wrapping_add(1);
    Some(span)
}

fn resolve_dropped(
    template: &ItemTemplate,
    table: &ItemTable,
    sources: &IconSources<'_>,
    cache: &mut DroppedItemCache,
) -> Option<CachedDroppedItem> {
    let view = StackWithTable::of_template(template, table);
    let icon = resolve(
        view,
        sources,
        &ItemModelContext::new(ItemDisplayContext::Ground),
    );
    icon.layers().next()?;
    let copies = cluster_count(template.count.get());
    if copies == 0 {
        return None;
    }
    let mut min_y = f32::INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    for layer in icon.layers() {
        let Some(span) = ensure_model_mesh(cache, layer.model, sources.models) else {
            continue;
        };
        min_y = min_y.min(span.min_y);
        min_z = min_z.min(span.min_z);
        max_z = max_z.max(span.max_z);
    }
    let lift = if min_y.is_finite() {
        -min_y + 0.0625
    } else {
        0.1875
    };
    let z_size = if min_z.is_finite() && max_z.is_finite() {
        (max_z - min_z).max(0.0)
    } else {
        0.25
    };
    Some(CachedDroppedItem {
        icon,
        lift,
        z_size,
        copies,
    })
}

fn append_item(
    cached: &CachedDroppedItem,
    position: DVec3,
    age_ticks: f32,
    network_id: i32,
    light: [f32; 2],
    mesh_spans: &HashMap<ModelId, MeshSpan>,
    scratch: &mut SyncScratch,
) {
    let phase = bob_offset(network_id);
    let hover = (age_ticks / 10.0 + phase).sin() * 0.1 + 0.1;
    let spin = age_ticks / 20.0 + phase;
    let (sin_y, cos_y) = spin.sin_cos();

    let block_ivec = position.floor().as_ivec3();
    let frac = (position - block_ivec.as_dvec3()).as_vec3();
    let base_offset = frac + Vec3::new(0.0, hover + cached.lift, 0.0);
    let block = block_ivec.to_array();
    let flat = cached.z_size <= 0.0625;
    let spread_z = cached.z_size * 1.5;

    for copy in 0..cached.copies {
        let co = copy_offset(network_id, copy, cached.copies, flat, spread_z);
        let inst_offset = (base_offset + rotate_y_vec3(co, cos_y, sin_y)).to_array();
        for layer in cached.icon.layers() {
            let Some(span) = mesh_spans.get(&layer.model) else {
                continue;
            };
            if span.vertex_count == 0 {
                continue;
            }
            let Ok(raw_index) = u32::try_from(scratch.raw_instances.len()) else {
                continue;
            };
            scratch.raw_instances.push(WorldItemInstance {
                block,
                offset: inst_offset,
                spin: [cos_y, sin_y],
                light,
                tints: layer.tints,
            });
            scratch.order.push(InstanceOrder {
                first_vertex: span.first_vertex,
                vertex_count: span.vertex_count,
                raw_index,
            });
        }
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn dropped_item_cache_dirty(
    item_models: Res<ItemModels>,
    table: Res<ItemTable>,
    registries: Res<CurrentRegistries>,
    links: Option<Res<CaseLinks>>,
    changed: Query<(), Or<(Added<ItemEntityStack>, Changed<ItemEntityStack>)>>,
    mut removed: RemovedComponents<ItemEntityStack>,
) -> bool {
    let has_removed = removed.read().count() > 0;
    has_removed
        || item_models.is_changed()
        || table.is_changed()
        || registries.is_changed()
        || links.is_some_and(|links| links.is_changed())
        || !changed.is_empty()
}

#[cfg_attr(mcrs_lint, mcrs::alloc_sites(12))]
fn update_dropped_item_cache(
    item_models: Res<ItemModels>,
    table: Res<ItemTable>,
    registries: Res<CurrentRegistries>,
    links: Option<Res<CaseLinks>>,
    all_stacks: Query<(Entity, &ItemEntityStack)>,
    changed_stacks: Query<
        (Entity, &ItemEntityStack),
        Or<(Added<ItemEntityStack>, Changed<ItemEntityStack>)>,
    >,
    mut removed: RemovedComponents<ItemEntityStack>,
    mut cache: ResMut<DroppedItemCache>,
) {
    let full_rebuild = item_models.is_changed()
        || table.is_changed()
        || registries.is_changed()
        || links.as_ref().is_some_and(DetectChanges::is_changed);
    let sources = IconSources {
        models: &item_models,
        registries: Some(&**registries),
        links: links.as_deref(),
    };
    let names = RegistryNames::new(&registries, &table);
    if full_rebuild {
        cache.entries.clear();
        cache.mesh_spans.clear();
        cache.mesh_vertices.clear();
        cache.mesh_revision = cache.mesh_revision.wrapping_add(1);
        for (entity, stack) in &all_stacks {
            if let Ok(Some(template)) = stack.0.read(&names)
                && let Some(cached) = resolve_dropped(&template, &table, &sources, &mut cache)
            {
                cache.entries.insert(entity, cached);
            }
        }
        removed.clear();
    } else {
        for entity in removed.read() {
            cache.entries.remove(&entity);
        }
        for (entity, stack) in &changed_stacks {
            match stack.0.read(&names) {
                Ok(Some(template)) => {
                    match resolve_dropped(&template, &table, &sources, &mut cache) {
                        Some(cached) => {
                            cache.entries.insert(entity, cached);
                        }
                        None => {
                            cache.entries.remove(&entity);
                        }
                    }
                }
                _ => {
                    cache.entries.remove(&entity);
                }
            }
        }
    }
}

fn build_batches(scratch: &mut SyncScratch) {
    scratch
        .order
        .sort_unstable_by_key(|entry| (entry.first_vertex, entry.vertex_count, entry.raw_index));
    let SyncScratch {
        raw_instances,
        order,
        sorted_instances,
        batches,
        ..
    } = scratch;
    for &entry in &*order {
        let Some(&instance) = raw_instances.get(entry.raw_index as usize) else {
            continue;
        };
        let Ok(inst_index) = u32::try_from(sorted_instances.len()) else {
            break;
        };
        if inst_index == u32::MAX {
            break;
        }
        sorted_instances.push(instance);
        match batches.last_mut() {
            Some(last)
                if last.first_vertex == entry.first_vertex
                    && last.vertex_count == entry.vertex_count =>
            {
                if let Some(next) = last.instance_count.checked_add(1) {
                    last.instance_count = next;
                }
            }
            _ => {
                batches.push(WorldItemBatch {
                    first_vertex: entry.first_vertex,
                    vertex_count: entry.vertex_count,
                    first_instance: inst_index,
                    instance_count: 1,
                });
            }
        }
    }
}

fn sync_world_items(
    cache: Res<DroppedItemCache>,
    time: Option<Res<Time<Fixed>>>,
    ticking: Option<Res<ServerTicking>>,
    columns: Option<Res<ColumnStore>>,
    dropped: Query<
        (
            Entity,
            &ClientEntity,
            &Motion,
            &TickRun,
            &Age,
            Option<&EntityLight>,
        ),
        With<ItemEntityStack>,
    >,
    mut flights: Query<(Entity, &mut PickupFlight)>,
    collectors: Query<(&Motion, &TickRun)>,
    local_player: Query<(&PhysicsTransform, &PreviousPosition), With<LocalPlayer>>,
    mut world_items: ResMut<WorldItems>,
    mut scratch: Local<SyncScratch>,
) {
    if scratch.synced_revisions != Some((cache.mesh_revision, world_items.mesh_revision)) {
        world_items.replace_meshes(&cache.mesh_vertices);
        scratch.synced_revisions = Some((cache.mesh_revision, world_items.mesh_revision));
    }
    if cache.entries.is_empty() || (dropped.is_empty() && flights.is_empty()) {
        world_items.clear();
        return;
    }
    let partial_tick = time.map_or(0.0, |time| time.overstep_fraction().clamp(0.0, 1.0));
    let flight_pt = if ticking.as_deref().is_none_or(ServerTicking::runs) {
        partial_tick
    } else {
        0.0
    };
    scratch.raw_instances.clear();
    scratch.order.clear();
    scratch.sorted_instances.clear();
    scratch.batches.clear();
    for (entity, client, motion, run, age, entity_light) in &dropped {
        if client.kind != EntityType::Item {
            continue;
        }
        let Some(cached) = cache.entries.get(&entity) else {
            continue;
        };
        let pt = run.partial_tick(partial_tick);
        let light = crate::entity_light::light_levels(
            entity_light.copied().unwrap_or(EntityLight::OPEN_SKY),
            0,
        );
        append_item(
            cached,
            motion.frame_position(pt),
            age.get() as f32 + pt,
            client.network_id,
            light,
            &cache.mesh_spans,
            &mut scratch,
        );
    }
    let local_position = local_player
        .single()
        .ok()
        .map(|(transform, previous)| previous.lerp(transform.translation, f64::from(flight_pt)));
    for (entity, mut flight) in &mut flights {
        let Some(cached) = cache.entries.get(&entity) else {
            continue;
        };
        let resolved = match flight.collector {
            PickupCollector::LocalPlayer => local_position,
            PickupCollector::Entity(collector) => collectors
                .get(collector)
                .ok()
                .map(|(motion, run)| motion.frame_position(run.partial_tick(flight_pt))),
        };
        let base_target = match resolved {
            Some(pos) => {
                if flight.last_target != pos {
                    flight.last_target = pos;
                }
                pos
            }
            None => flight.last_target,
        };
        let target = base_target + DVec3::Y * 0.5;
        let progress = f64::from(flight.progress(flight_pt));
        let position = flight.start.lerp(target, progress);
        let sampled = columns.as_deref().map_or(EntityLight::OPEN_SKY, |columns| {
            let block = position.floor().as_ivec3();
            crate::entity_light::sample(columns, BlockPos::new(block.x, block.y, block.z))
        });
        let light = crate::entity_light::light_levels(sampled, 0);
        append_item(
            cached,
            position,
            flight.start_age as f32 + f32::from(flight.ticks) + flight_pt,
            flight.item_network_id,
            light,
            &cache.mesh_spans,
            &mut scratch,
        );
    }
    build_batches(&mut scratch);
    world_items.replace_instances(&scratch.sorted_instances, &scratch.batches);
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;
    use mcrs_minecraft_entity_visual::Placement;
    use mcrs_minecraft_item_model::item_model_bake::bake_all;
    use mcrs_minecraft_item_stack::{Count, ItemStack};
    use mcrs_minecraft_item_stack_wire::WireStack;
    use mcrs_minecraft_registry_fixtures::{item_kind, test_item_table, test_registries};
    use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;
    use mcrs_minecraft_resource_set::sprite_atlas::SpriteLimits;

    fn test_app() -> App {
        let pack = ResourceSet::corpus().unwrap();
        let mut sprites = SpriteRegistry::default();
        sprites.load_atlases(pack, SpriteLimits::default());
        let baked = bake_all(pack, &mut sprites).unwrap();
        let mut app = App::new();
        app.add_message::<mcrs_minecraft_client_connection::ConnectionEnded>()
            .add_plugins(DroppedItemsPlugin)
            .insert_resource(WorldItems::default())
            .insert_resource(baked.models)
            .insert_resource(test_item_table())
            .insert_resource(CurrentRegistries::new(test_registries().clone()));
        app
    }

    fn wire_item(table: &ItemTable, name: &str, count: u8) -> WireStack {
        let stack = ItemStack::new(item_kind(name), Count::new(count).unwrap());
        let names = RegistryNames::new(test_registries(), table);
        WireStack::write(Some(stack.as_template()), &names).unwrap()
    }

    fn wire_stone(table: &ItemTable, count: u8) -> WireStack {
        wire_item(table, "minecraft:stone", count)
    }

    #[test]
    fn dropped_item_plugin_scales_instances_holds_revisions_and_clears_on_despawn() {
        let mut app = test_app();
        let table = *app.world().resource::<ItemTable>();
        let entity = app
            .world_mut()
            .spawn((
                ClientEntity {
                    network_id: 42,
                    uuid: mcrs_minecraft_protocol::uuid::Uuid::default(),
                    kind: EntityType::Item,
                },
                Motion::new(
                    Placement::new(DVec3::new(0.5, 64.0, 0.5), 0.0, 0.0),
                    DVec3::new(0.5, 64.0, 0.5),
                ),
                TickRun::default(),
                Age::new(0),
                ItemEntityStack(wire_stone(&table, 1)),
            ))
            .id();

        app.update();
        let single_mesh_len = app.world().resource::<WorldItems>().mesh_vertices.len();
        let single_mesh_rev = app.world().resource::<WorldItems>().mesh_revision;
        let single_inst_rev = app.world().resource::<WorldItems>().instance_revision;
        assert!(single_mesh_len > 0);
        assert!(single_mesh_rev > 0);
        assert!(single_inst_rev > 0);
        assert_eq!(app.world().resource::<WorldItems>().instances.len(), 1);
        assert_eq!(app.world().resource::<WorldItems>().batches.len(), 1);

        app.update();
        assert_eq!(
            app.world().resource::<WorldItems>().mesh_revision,
            single_mesh_rev
        );
        assert_eq!(
            app.world().resource::<WorldItems>().instance_revision,
            single_inst_rev
        );

        for (count, copies) in [(2, 2), (17, 3), (33, 4), (49, 5)] {
            app.world_mut()
                .entity_mut(entity)
                .insert(ItemEntityStack(wire_stone(&table, count)));
            app.update();
            let world_items = app.world().resource::<WorldItems>();
            assert_eq!(
                world_items.instances.len(),
                copies,
                "count {count} renders {copies} copies"
            );
            assert_eq!(world_items.batches.len(), 1);
            assert_eq!(world_items.batches[0].instance_count, copies as u32);
            assert_eq!(world_items.mesh_vertices.len(), single_mesh_len);
            assert_eq!(world_items.mesh_revision, single_mesh_rev);
        }

        let before_despawn = app.world().resource::<WorldItems>().instance_revision;
        app.world_mut().entity_mut(entity).despawn();
        app.update();
        let world_items = app.world().resource::<WorldItems>();
        assert!(world_items.instances.is_empty());
        assert!(world_items.batches.is_empty());
        assert!(world_items.instance_revision > before_despawn);
    }

    #[test]
    fn gpu_instance_transform_matches_mat4_display_and_spin() {
        let mut app = test_app();
        let table = *app.world().resource::<ItemTable>();
        let stone = wire_stone(&table, 1);
        let position = DVec3::new(0.37, 64.42, 0.81);
        let network_id = 17;
        let age = 13;
        app.world_mut().spawn((
            ClientEntity {
                network_id,
                uuid: mcrs_minecraft_protocol::uuid::Uuid::default(),
                kind: EntityType::Item,
            },
            Motion::new(Placement::new(position, 0.0, 0.0), position),
            TickRun::default(),
            Age::new(age),
            ItemEntityStack(stone),
        ));
        app.update();

        let item_models = app.world().resource::<ItemModels>();
        let cache = app.world().resource::<DroppedItemCache>();
        let world_items = app.world().resource::<WorldItems>();
        let cached = cache.entries.values().next().unwrap();
        assert_eq!(world_items.batches.len(), 1);
        let batch = world_items.batches[0];
        let instance = world_items.instances[batch.first_instance as usize];
        let layer = cached.icon.layers().next().unwrap();
        let baked = item_models.model(layer.model).unwrap();
        let display = baked.display_matrix(DisplayContext::Ground);
        let phase = bob_offset(network_id);
        let hover = (age as f32 / 10.0 + phase).sin() * 0.1 + 0.1;
        let spin = age as f32 / 20.0 + phase;
        let (sin_y, cos_y) = spin.sin_cos();
        let block = position.floor().as_ivec3();
        let frac = (position - block.as_dvec3()).as_vec3();
        let base_offset = frac + Vec3::new(0.0, hover + cached.lift, 0.0);
        let rot_y = Mat4::from_cols(
            glam::Vec4::new(cos_y, 0.0, -sin_y, 0.0),
            glam::Vec4::Y,
            glam::Vec4::new(sin_y, 0.0, cos_y, 0.0),
            glam::Vec4::W,
        );
        let full_matrix = Mat4::from_translation(base_offset) * rot_y * display;
        let normal_matrix = Mat3::from_mat4(full_matrix).inverse().transpose();

        let [baked_v0] = [world_items.mesh_vertices[batch.first_vertex as usize]];
        let local_pos = baked.quads[0].positions[0];
        let local_norm = baked.quads[0].normal;
        let expected_pos = full_matrix.transform_point3(local_pos);
        let expected_norm = (normal_matrix * local_norm).normalize_or(local_norm);

        let actual_pos = Vec3::from_array(instance.offset)
            + rotate_y_vec3(
                Vec3::from_array(baked_v0.position),
                instance.spin[0],
                instance.spin[1],
            );
        let actual_norm = rotate_y_vec3(
            Vec3::from_array(baked_v0.normal),
            instance.spin[0],
            instance.spin[1],
        );

        assert_eq!(instance.block, block.to_array());
        assert!(
            actual_pos.abs_diff_eq(expected_pos, 1e-5),
            "position mismatch: {actual_pos} vs {expected_pos}"
        );
        assert!(
            actual_norm.abs_diff_eq(expected_norm, 1e-5),
            "normal mismatch: {actual_norm} vs {expected_norm}"
        );
    }

    #[test]
    fn many_dropped_items_share_baked_mesh_and_coalesce_batches() {
        let mut app = test_app();
        let table = *app.world().resource::<ItemTable>();
        let stone = wire_stone(&table, 1);
        let shard = wire_item(&table, "minecraft:amethyst_shard", 1);

        let spawn_item = |app: &mut App, network_id: i32, pos: DVec3, stack: WireStack| {
            app.world_mut().spawn((
                ClientEntity {
                    network_id,
                    uuid: mcrs_minecraft_protocol::uuid::Uuid::default(),
                    kind: EntityType::Item,
                },
                Motion::new(Placement::new(pos, 0.0, 0.0), pos),
                TickRun::default(),
                Age::new(0),
                ItemEntityStack(stack),
            ));
        };

        spawn_item(&mut app, 10, DVec3::new(0.5, 64.0, 0.5), stone.clone());
        spawn_item(&mut app, 11, DVec3::new(0.5, 64.0, 1.5), shard.clone());
        app.update();
        let pair_mesh_verts = app.world().resource::<WorldItems>().mesh_vertices.len();
        let pair_mesh_rev = app.world().resource::<WorldItems>().mesh_revision;
        assert!(pair_mesh_verts > 0);

        for i in 1..200 {
            spawn_item(
                &mut app,
                i * 2 + 10,
                DVec3::new(f64::from(i), 64.0, 0.5),
                stone.clone(),
            );
            spawn_item(
                &mut app,
                i * 2 + 11,
                DVec3::new(f64::from(i), 64.0, 1.5),
                shard.clone(),
            );
        }

        app.update();
        let world_items = app.world().resource::<WorldItems>();
        assert_eq!(world_items.instances.len(), 400);
        assert_eq!(world_items.batches.len(), 2);
        assert_eq!(world_items.mesh_vertices.len(), pair_mesh_verts);
        assert_eq!(world_items.mesh_revision, pair_mesh_rev);
        let mut next_instance = 0u32;
        for batch in &world_items.batches {
            assert_eq!(batch.first_instance, next_instance);
            assert!(batch.vertex_count > 0);
            assert!(
                (batch.first_vertex + batch.vertex_count) as usize
                    <= world_items.mesh_vertices.len()
            );
            next_instance += batch.instance_count;
        }
        assert_eq!(next_instance, 400);
    }

    #[test]
    fn pickup_flight_tracks_collector_respects_pause_and_clears_on_session_end() {
        let mut app = test_app();
        let table = *app.world().resource::<ItemTable>();
        let mut time = Time::<Fixed>::default();
        time.advance_to(std::time::Duration::from_millis(25));
        let mut ticking = ServerTicking::new(20.0);
        ticking.frozen = true;
        ticking.decide();
        app.insert_resource(time);
        app.insert_resource(ticking);

        let collector = app
            .world_mut()
            .spawn((
                Motion::new(
                    Placement::new(DVec3::new(4.0, 64.0, 0.0), 0.0, 0.0),
                    DVec3::new(4.0, 64.0, 0.0),
                ),
                TickRun::default(),
            ))
            .id();
        let flight = app
            .world_mut()
            .spawn((
                PickupFlight {
                    item_network_id: 77,
                    start: DVec3::new(0.0, 64.0, 0.0),
                    collector: PickupCollector::Entity(collector),
                    last_target: DVec3::new(1.0, 64.0, 0.0),
                    start_age: 0,
                    ticks: 1,
                },
                ItemEntityStack(wire_stone(&table, 1)),
            ))
            .id();

        app.update();
        let frozen_instances = app.world().resource::<WorldItems>().instances.to_vec();
        assert!(!frozen_instances.is_empty());
        assert_eq!(
            app.world().get::<PickupFlight>(flight).unwrap().last_target,
            DVec3::new(4.0, 64.0, 0.0)
        );

        app.world_mut().entity_mut(collector).despawn();
        app.update();
        assert_eq!(
            app.world().get::<PickupFlight>(flight).unwrap().last_target,
            DVec3::new(4.0, 64.0, 0.0)
        );
        assert_eq!(
            app.world().resource::<WorldItems>().instances.as_slice(),
            frozen_instances.as_slice()
        );

        app.world_mut()
            .write_message(mcrs_minecraft_client_connection::ConnectionEnded {
                reason: mcrs_minecraft_client_connection::ConnectionEnd::Left,
            });
        app.update();
        assert!(app.world().resource::<WorldItems>().instances.is_empty());
        assert!(app.world().resource::<WorldItems>().batches.is_empty());
    }

    #[test]
    fn dropped_item_plugin_runs_without_world_items_resource() {
        let mut app = App::new();
        app.add_message::<mcrs_minecraft_client_connection::ConnectionEnded>()
            .add_plugins(DroppedItemsPlugin);
        app.update();
    }
}
