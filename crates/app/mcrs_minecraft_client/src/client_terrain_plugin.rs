use bevy::input::common_conditions::input_just_pressed;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_terrain::block_catalog::BlockCatalog;
use mcrs_minecraft_client_terrain::cave::CavePlugin;
use mcrs_minecraft_client_terrain::stream;
use mcrs_minecraft_client_terrain::terrain_debug_entry::TerrainDebugEntryPlugin;
use mcrs_minecraft_client_terrain::tint::BiomeTints;

use crate::config;
use crate::vanilla::VanillaAssets;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_entity_view::{
    ClientEntityRenderPlugin, NameTagPlugin, NameTagVisibility, SignTextPlugin, ViewmodelSyncPlugin,
};
use mcrs_minecraft_client_local_player::{Attack, BlockCracks, LocalBlockBroken};
use mcrs_minecraft_client_player::{LocalMotion, LocalPlayerBody, LocalPlayerTick};
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_client_world::block_target::Target;
use mcrs_minecraft_client_world::frame_target::{FrameTarget, FrameTargetSystems};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_engine_entity_visual::CameraMode;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{ClientEntity, Living, Motion, SyncedData};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_gui_hud::HudVisibility;
use mcrs_minecraft_particle::ParticleOptions;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundLevelEvent, ClientboundLevelParticles,
};
use mcrs_minecraft_render_frame::CameraWorldPosition;
use mcrs_minecraft_render_overlay::{BlockOverlay, BlockOverlayPlugin, load_destroy_stages};
use mcrs_minecraft_render_particles::{
    BlockChipSprite, ParticlePool, ParticlesPlugin, block_chip_sprite_from_info,
    load_particle_textures, spawn_block_break_chips, spawn_block_hit_chips, spawn_crit,
    spawn_damage_indicator, spawn_flame, spawn_poof, spawn_rain_splash, spawn_smoke, spawn_sweep,
    spawn_underwater_bubble, spawn_water_splash,
};
use mcrs_minecraft_render_shadow::{
    EntityShadowPlugin, EntityShadows, ShadowCaster, ShadowSettings, ShadowSurface,
    load_shadow_texture,
};
use mcrs_minecraft_render_viewmodel::{ViewmodelPlugin, load_default_viewmodel_skins};
use mcrs_minecraft_render_weather::{BiomeClimateTable, PrecipitationKind, Roofs};
use mcrs_minecraft_volume::{BiomeVolume, BlockVolume, LightVolume};
use mcrs_voxel::{BlockPos, BlockStateId};

pub struct ClientTerrainPlugin {
    pub limits: config::TerrainLimits,
    pub cull_keys: CullKeys,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CullKeys {
    #[default]
    Bound,
    Unbound,
}

impl Plugin for ClientTerrainPlugin {
    fn build(&self, app: &mut App) {
        let knobs = config::Knobs::of(app);
        let (budget, uploads, cave) = knobs.terrain(self.limits);
        app.add_plugins(mcrs_minecraft_render::TerrainPlugin {
            budget: budget.clone(),
            uploads: uploads.clone(),
        })
        .add_plugins(mcrs_minecraft_render_probe::ProbePlugin {
            heat: knobs.gpu_hot(),
            timestamps: knobs.pass_timestamps(),
        })
        .add_plugins(mcrs_minecraft_gui_render::GuiItemsPlugin)
        .add_plugins(ClientEntityRenderPlugin)
        .add_plugins(BlockOverlayPlugin)
        .add_plugins(ViewmodelPlugin)
        .add_plugins(ViewmodelSyncPlugin)
        .add_plugins(ParticlesPlugin)
        .add_plugins(EntityShadowPlugin)
        .add_systems(
            OnEnter(VanillaAssets::Ready),
            (
                load_destroy_stages,
                load_default_viewmodel_skins,
                load_particle_textures,
                load_shadow_texture,
            ),
        )
        .add_observer(on_level_event_particles)
        .add_observer(on_level_particles_packet)
        .add_systems(
            FixedUpdate,
            (
                emit_local_block_break_chips.after(LocalPlayerTick),
                emit_block_hit_chips.after(LocalPlayerTick),
                emit_water_and_rain_particles,
            ),
        )
        .add_systems(
            PostUpdate,
            (
                sync_block_overlay.after(FrameTargetSystems),
                sync_entity_shadows.after(TransformSystems::Propagate),
            ),
        )
        .add_plugins(SignTextPlugin)
        .add_plugins(NameTagPlugin)
        .add_systems(
            Update,
            show_name_tags.run_if(resource_exists_and_changed::<HudVisibility>),
        )
        .insert_resource(mcrs_minecraft_render_terrain::Occlusion(knobs.occlusion()))
        .add_plugins(stream::StreamPlugin::new(
            budget,
            uploads,
            stream::MeshPacing {
                per_frame: knobs.mesh_per_frame(),
                in_flight: knobs.mesh_in_flight(),
            },
            VanillaAssets::Ready,
        ))
        .insert_resource(cave)
        .add_plugins(CavePlugin)
        .add_plugins(TerrainDebugEntryPlugin)
        .add_systems(
            Update,
            step_debug_view.run_if(input_just_pressed(KeyCode::F10)),
        );
        if self.cull_keys == CullKeys::Bound {
            app.add_systems(
                Update,
                toggle_culls.run_if(
                    input_just_pressed(KeyCode::KeyO).or_else(input_just_pressed(KeyCode::F8)),
                ),
            );
        }
        #[cfg(not(target_family = "wasm"))]
        app.add_plugins(mcrs_minecraft_client_terrain::title::TitlePanoramaPlugin);
        if let Some(tick) = knobs.frozen_time() {
            app.insert_resource(mcrs_minecraft_render_sprites::PinnedTick(tick));
        }
    }
}

fn show_name_tags(hud: Res<HudVisibility>, mut tags: ResMut<NameTagVisibility>) {
    tags.set_if_neq(match *hud {
        HudVisibility::Shown => NameTagVisibility::Shown,
        HudVisibility::Hidden => NameTagVisibility::Hidden,
    });
}

fn sync_block_overlay(
    player: Option<Single<(&FrameTarget, Option<&PlayerGameMode>), With<Player>>>,
    hud: Option<Res<HudVisibility>>,
    cracks: Option<Res<BlockCracks>>,
    blocks: Option<Res<Blocks>>,
    store: Option<Res<ColumnStore>>,
    mut overlay: ResMut<BlockOverlay>,
) {
    let (Some(blocks), Some(store)) = (blocks, store) else {
        return;
    };
    let hud_hidden = hud.is_some_and(|hud| *hud == HudVisibility::Hidden);
    match player {
        Some(player) => {
            let (frame_target, mode) = player.into_inner();
            let mode = mode.map_or(GameMode::Survival, |mode| mode.0);
            let pos = match frame_target.0 {
                Some(Target::Block(hit)) => Some(hit.pos),
                _ => None,
            };
            let state = pos.and_then(|pos| store.block(pos).ok());
            overlay.set_selection_state(pos, state, &blocks.0, mode, hud_hidden);
        }
        None => overlay.set_selection(None, &[], GameMode::Spectator, true),
    }
    if let Some(cracks) = cracks {
        overlay.set_crack_states(
            cracks
                .iter()
                .filter_map(|crack| Some((crack.pos, crack.stage, store.block(crack.pos).ok()?))),
            &blocks.0,
        );
    }
}

fn sample_particle_light(store: &ColumnStore, pos: BlockPos, face: Option<Direction>) -> f32 {
    let light_at = |p: BlockPos| {
        store.light(p).ok().map(|packed| {
            let block_light = packed >> 4;
            let sky_light = packed & 0x0f;
            f32::from(block_light.max(sky_light)) / 15.0
        })
    };
    let level = if let Some(face) = face {
        let n = face.normal();
        let outside = BlockPos::new(pos.x + n.x, pos.y + n.y, pos.z + n.z);
        light_at(outside).or_else(|| light_at(pos)).unwrap_or(1.0)
    } else {
        let mut best: Option<f32> = light_at(pos);
        for dir in Direction::ALL {
            let n = dir.normal();
            let neighbor = BlockPos::new(pos.x + n.x, pos.y + n.y, pos.z + n.z);
            if let Some(val) = light_at(neighbor) {
                best = Some(best.map_or(val, |cur| cur.max(val)));
            }
        }
        best.unwrap_or(1.0)
    };
    level.clamp(0.15, 1.0)
}

fn resolve_block_chip(
    state: BlockStateId,
    pos: BlockPos,
    face: Option<Direction>,
    catalog: &BlockCatalog,
    store: &ColumnStore,
    tints: Option<&BiomeTints>,
) -> Option<BlockChipSprite> {
    let (info, sprites) = catalog.lookup_block_sprite(state.number())?;
    let biome_id = store.biome_at(pos).ok().unwrap_or(0);
    let biome = tints.and_then(|table| table.get(usize::from(biome_id)));
    let mut chip = block_chip_sprite_from_info(info, sprites, face, |tint| {
        biome.map_or([1.0, 1.0, 1.0], |entry| entry.rgb_for(tint, pos.x, pos.z))
    })?;
    let light = sample_particle_light(store, pos, face);
    chip.tint = [
        chip.tint[0] * light,
        chip.tint[1] * light,
        chip.tint[2] * light,
    ];
    Some(chip)
}

fn on_level_event_particles(
    event: On<Received<ClientboundLevelEvent>>,
    blocks: Option<Res<Blocks>>,
    catalog: Option<Res<BlockCatalog>>,
    store: Option<Res<ColumnStore>>,
    tints: Option<Res<BiomeTints>>,
    mut pool: ResMut<ParticlePool>,
    mut seed: Local<u64>,
) {
    let (Some(packet), Some(blocks), Some(catalog), Some(store)) =
        (event.packet(), blocks, catalog, store)
    else {
        return;
    };
    if packet.effect != 2001 {
        return;
    }
    let Ok(state_num) = u16::try_from(packet.effect_data) else {
        return;
    };
    let Some(state) = BlockStateId::checked(state_num, blocks.0.state_count()) else {
        return;
    };
    if let Some(sprite) =
        resolve_block_chip(state, packet.pos, None, &catalog, &store, tints.as_deref())
    {
        *seed = seed.wrapping_add(1);
        spawn_block_break_chips(&mut pool, packet.pos, sprite, *seed);
    }
}

fn emit_local_block_break_chips(
    mut broken: MessageReader<LocalBlockBroken>,
    catalog: Option<Res<BlockCatalog>>,
    store: Option<Res<ColumnStore>>,
    tints: Option<Res<BiomeTints>>,
    mut pool: ResMut<ParticlePool>,
    mut seed: Local<u64>,
) {
    let (Some(catalog), Some(store)) = (catalog, store) else {
        return;
    };
    for event in broken.read() {
        if let Some(sprite) = resolve_block_chip(
            event.state,
            event.pos,
            None,
            &catalog,
            &store,
            tints.as_deref(),
        ) {
            *seed = seed.wrapping_add(1);
            spawn_block_break_chips(&mut pool, event.pos, sprite, *seed);
        }
    }
}

fn on_level_particles_packet(
    event: On<Received<ClientboundLevelParticles>>,
    blocks: Option<Res<Blocks>>,
    catalog: Option<Res<BlockCatalog>>,
    store: Option<Res<ColumnStore>>,
    tints: Option<Res<BiomeTints>>,
    mut pool: ResMut<ParticlePool>,
    mut seed: Local<u64>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    *seed = seed.wrapping_add(1);
    let count = usize::try_from(packet.count.0).unwrap_or(1).max(1);
    let vel = Vec3::from_array(packet.max_speed);
    let spread = Vec3::from_array(packet.dist);
    match &packet.particle {
        ParticleOptions::Crit => spawn_crit(&mut pool, packet.pos, vel, count, false, *seed),
        ParticleOptions::EnchantedHit => spawn_crit(&mut pool, packet.pos, vel, count, true, *seed),
        ParticleOptions::DamageIndicator => {
            spawn_damage_indicator(&mut pool, packet.pos, count, *seed);
        }
        ParticleOptions::SweepAttack => spawn_sweep(&mut pool, packet.pos, 1.0, *seed),
        ParticleOptions::Poof | ParticleOptions::Cloud => {
            spawn_poof(&mut pool, packet.pos, spread, count, *seed);
        }
        ParticleOptions::Smoke | ParticleOptions::LargeSmoke => {
            spawn_smoke(&mut pool, packet.pos, vel, count, *seed);
        }
        ParticleOptions::Flame | ParticleOptions::SmallFlame => {
            spawn_flame(&mut pool, packet.pos, vel, *seed);
        }
        ParticleOptions::Splash => {
            spawn_water_splash(&mut pool, packet.pos, vel, count, *seed);
        }
        ParticleOptions::Bubble | ParticleOptions::BubbleColumnUp => {
            spawn_underwater_bubble(&mut pool, packet.pos, vel, None, *seed);
        }
        ParticleOptions::Rain => spawn_rain_splash(&mut pool, packet.pos, *seed),
        ParticleOptions::Block(block) | ParticleOptions::BlockCrumble(block) => {
            if let (Some(blocks), Some(catalog), Some(store)) = (blocks, catalog, store)
                && let Ok(state_num) = u16::try_from(block.block_state.0)
                && let Some(state) = BlockStateId::checked(state_num, blocks.0.state_count())
            {
                let pos = BlockPos::new(
                    packet.pos.x.floor() as i32,
                    packet.pos.y.floor() as i32,
                    packet.pos.z.floor() as i32,
                );
                if let Some(sprite) =
                    resolve_block_chip(state, pos, None, &catalog, &store, tints.as_deref())
                {
                    spawn_block_break_chips(&mut pool, pos, sprite, *seed);
                }
            }
        }
        _ => {}
    }
}

fn emit_block_hit_chips(
    attack: Option<Res<Attack>>,
    cracks: Option<Res<BlockCracks>>,
    catalog: Option<Res<BlockCatalog>>,
    store: Option<Res<ColumnStore>>,
    tints: Option<Res<BiomeTints>>,
    mut pool: ResMut<ParticlePool>,
    mut tick_counter: Local<u64>,
) {
    let (Some(catalog), Some(store)) = (catalog, store) else {
        return;
    };
    *tick_counter = tick_counter.wrapping_add(1);
    let local_hit = attack.as_deref().and_then(Attack::active_hit);
    if let Some((pos, face)) = local_hit
        && let Ok(state) = store.block(pos)
        && let Some(sprite) =
            resolve_block_chip(state, pos, Some(face), &catalog, &store, tints.as_deref())
    {
        spawn_block_hit_chips(&mut pool, pos, face, sprite, *tick_counter);
    }
    if let Some(cracks) = cracks {
        for crack in cracks.iter() {
            if local_hit.is_some_and(|(pos, _)| pos == crack.pos) {
                continue;
            }
            if let Ok(state) = store.block(crack.pos)
                && let Some(sprite) = resolve_block_chip(
                    state,
                    crack.pos,
                    Some(Direction::Up),
                    &catalog,
                    &store,
                    tints.as_deref(),
                )
            {
                spawn_block_hit_chips(&mut pool, crack.pos, Direction::Up, sprite, *tick_counter);
            }
        }
    }
}

fn emit_water_and_rain_particles(
    player: Option<Single<(&LocalMotion, Option<&SyncedData>), With<Player>>>,
    weather: Option<Res<WeatherLevel>>,
    roofs: Option<Res<Roofs>>,
    climates: Option<Res<BiomeClimateTable>>,
    camera: Option<Res<CameraWorldPosition>>,
    mut pool: ResMut<ParticlePool>,
    mut was_in_water: Local<bool>,
    mut seed: Local<u64>,
) {
    *seed = seed.wrapping_add(1);
    if let Some(player) = player {
        let (motion, synced) = player.into_inner();
        let body = &motion.0.body;
        if body.in_water && !*was_in_water {
            spawn_water_splash(&mut pool, body.position, body.velocity.as_vec3(), 12, *seed);
        }
        if body.in_water && body.velocity.length_squared() > 0.002 && seed.is_multiple_of(2) {
            let surface = Some(body.position.y + body.water_height.max(0.5));
            spawn_underwater_bubble(
                &mut pool,
                body.position,
                body.velocity.as_vec3(),
                surface,
                *seed,
            );
        }
        if body.eyes_in_water
            && synced.is_some_and(|data| data.air_supply <= 0)
            && seed.is_multiple_of(5)
        {
            let eye = body.position + DVec3::new(0.0, 1.2, 0.0);
            let surface = Some(body.position.y + body.water_height.max(1.5));
            spawn_underwater_bubble(&mut pool, eye, Vec3::new(0.0, 0.06, 0.0), surface, *seed);
        }
        *was_in_water = body.in_water;
    }
    if let (Some(weather), Some(roofs), Some(camera)) = (weather, roofs, camera)
        && weather.rain > 0.05
        && roofs.sky_light()
    {
        let cx = camera.0.x.floor() as i32;
        let cz = camera.0.z.floor() as i32;
        let mixed = seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .rotate_left(27)
            .wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let dx = ((mixed % 17) as i32) - 8;
        let dz = (((mixed >> 32) % 17) as i32) - 8;
        if let Some(surface) = roofs.surface_at(cx + dx, cz + dz)
            && climates.as_deref().is_none_or(|climates| {
                climates.precipitation_at(surface.biome_id, surface.y + 1, roofs.sky_light())
                    == PrecipitationKind::Rain
            })
        {
            spawn_rain_splash(
                &mut pool,
                DVec3::new(
                    f64::from(cx + dx) + 0.5,
                    f64::from(surface.top) + 0.02,
                    f64::from(cz + dz) + 0.5,
                ),
                *seed,
            );
        }
    }
}

fn sample_shadow_light(store: &ColumnStore, pos: BlockPos, top: f32) -> f32 {
    let above = BlockPos::new(pos.x, pos.y.saturating_add(1), pos.z);
    let packed = if top < 1.0 {
        store.light(pos).or_else(|_| store.light(above))
    } else {
        store.light(above).or_else(|_| store.light(pos))
    };
    packed.ok().map_or(1.0, |packed| {
        let block_light = packed >> 4;
        let sky_light = packed & 0x0f;
        (f32::from(block_light.max(sky_light)) / 15.0).clamp(0.0, 1.0)
    })
}

fn sync_entity_shadows(
    camera: Option<Res<CameraWorldPosition>>,
    mode: Option<Res<CameraMode>>,
    settings: Res<ShadowSettings>,
    blocks: Option<Res<Blocks>>,
    store: Option<Res<ColumnStore>>,
    entities: Query<(&Motion, &SyncedData, Option<&LocalPlayerBody>), With<Living>>,
    items: Query<(&ClientEntity, &Motion), Without<Living>>,
    mut shadows: ResMut<EntityShadows>,
    mut casters: Local<Vec<ShadowCaster>>,
) {
    let (Some(camera), Some(blocks), Some(store)) = (camera, blocks, store) else {
        return;
    };
    casters.clear();
    let first_person = mode.is_none_or(|m| m.is_first_person());
    for (motion, data, local_body) in &entities {
        if local_body.is_some() && first_person {
            continue;
        }
        let feet_in_fluid = store
            .block(BlockPos::new(
                motion.current.position.x.floor() as i32,
                motion.current.position.y.floor() as i32,
                motion.current.position.z.floor() as i32,
            ))
            .ok()
            .is_some_and(|state| blocks.0.state(state).fluid.is_some());
        if data.is_invisible() || motion.in_water || feet_in_fluid {
            continue;
        }
        casters.push(ShadowCaster {
            position: motion.current.position,
            radius: 0.45,
            alpha_scale: 1.0,
        });
    }
    for (client, motion) in &items {
        if client.kind != EntityType::Item || motion.in_water {
            continue;
        }
        casters.push(ShadowCaster {
            position: motion.current.position,
            radius: 0.15,
            alpha_scale: 0.75,
        });
    }
    shadows.update(camera.0, *settings, &casters, |pos| {
        let state = store.block(pos).ok()?;
        let shape = blocks.0.shape(blocks.0.state(state).collision_shape);
        let top = shape.iter().map(|b| b.max.y as f32).reduce(f32::max)?;
        if top <= 0.0 {
            return None;
        }
        Some(ShadowSurface {
            pos,
            top_y: pos.y as f32 + top,
            light: sample_shadow_light(&store, pos, top),
        })
    });
}

fn step_debug_view(
    keys: Res<ButtonInput<KeyCode>>,
    views: Res<mcrs_minecraft_render::DebugViews>,
    mut selected: ResMut<mcrs_minecraft_render::SelectedView>,
) {
    if keys.just_pressed(KeyCode::F10) {
        let back = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        selected.set_if_neq(mcrs_minecraft_render::SelectedView(
            views.step(selected.0, back),
        ));
    }
}

fn toggle_culls(
    keys: Res<ButtonInput<KeyCode>>,
    mut occlusion: ResMut<mcrs_minecraft_render_terrain::Occlusion>,
    mut quad_cull: ResMut<mcrs_minecraft_render_terrain::QuadCull>,
) {
    if keys.just_pressed(KeyCode::KeyO) {
        occlusion.0 = !occlusion.0;
        info!(on = occlusion.0, "occlusion culling");
    }
    if keys.just_pressed(KeyCode::F8) {
        quad_cull.0 = !quad_cull.0;
        info!(on = quad_cull.0, "per-quad culling");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_render::{DebugViews, SelectedView};

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
    }

    fn release(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(key);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
    }

    #[test]
    fn f10_steps_forward_and_shift_f10_steps_back() {
        let mut views = DebugViews::default();
        let first = views.register("first");
        let second = views.register("second");
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<SelectedView>()
            .insert_resource(views)
            .add_systems(
                Update,
                step_debug_view.run_if(input_just_pressed(KeyCode::F10)),
            );
        let selected = |app: &App| app.world().resource::<SelectedView>().0;

        press(&mut app, KeyCode::F10);
        assert_eq!(selected(&app), Some(first));
        release(&mut app, KeyCode::F10);
        press(&mut app, KeyCode::F10);
        assert_eq!(selected(&app), Some(second));
        release(&mut app, KeyCode::F10);
        press(&mut app, KeyCode::F10);
        assert_eq!(selected(&app), None);
        release(&mut app, KeyCode::F10);

        press(&mut app, KeyCode::ShiftLeft);
        press(&mut app, KeyCode::F10);
        assert_eq!(selected(&app), Some(second));
    }

    #[test]
    fn sample_shadow_light_reads_column_light_instead_of_constant_full_brightness() {
        use std::borrow::Cow;

        use mcrs_minecraft_client_column::{Column, Section};
        use mcrs_minecraft_protocol_clientbound::chunk::{LightChunk, LightData};
        use mcrs_minecraft_protocol_clientbound::light_codec::unpack_light_data;
        use mcrs_voxel::{ColumnPos, LocalPos};

        let mut store = ColumnStore::default();
        let col_pos = ColumnPos::new(0, 0);
        store.enter(mcrs_minecraft_volume::ColumnLayout::new(0, 1).unwrap());
        store.insert(col_pos, Column::unlit(0, vec![Some(Section::air())]));
        assert_eq!(
            sample_shadow_light(&store, BlockPos::new(4, 3, 4), 1.0),
            0.0
        );

        let mut sky_nibbles = [0u8; 2048];
        let idx = LocalPos::new(4, 4, 4).index();
        sky_nibbles[idx >> 1] = if idx & 1 == 0 { 12 } else { 12 << 4 };
        let update = unpack_light_data(
            LightData {
                sky_light_mask: Cow::Owned(vec![1u64 << 1]),
                sky_light_arrays: Cow::Owned(vec![LightChunk(sky_nibbles)]),
                ..Default::default()
            },
            3,
        )
        .unwrap();
        store.relight(col_pos, &update);
        let lit = sample_shadow_light(&store, BlockPos::new(4, 3, 4), 1.0);
        assert!((lit - 12.0 / 15.0).abs() < 1e-6, "got {lit}");
    }

    #[test]
    fn rain_splash_particles_gate_on_sky_light_and_biome_precipitation() {
        use mcrs_minecraft_client_column::{Column, Section};
        use mcrs_minecraft_render_weather::BiomeClimate;
        use mcrs_voxel::{ColumnPos, LocalPos};

        let blocks = mcrs_minecraft_registry_fixtures::test_corpus().0.clone();
        let stone = blocks.default_state("minecraft:stone").unwrap();

        let run_case = |sky_light: bool, has_precipitation: bool, base_temperature: f32| -> usize {
            let mut section = Section::air();
            for z in 0..16u8 {
                for x in 0..16u8 {
                    section.blocks[LocalPos::new(x, 4, z).index()] = stone;
                }
            }
            let column = Column::unlit(0, vec![Some(section)]);
            let mut roofs = Roofs::default();
            roofs.set_sky_light(sky_light);
            for cz in -1..=1 {
                for cx in -1..=1 {
                    roofs.scan_column(ColumnPos::new(cx, cz), &column, &blocks);
                }
            }
            let climates = BiomeClimateTable::from_entries(vec![BiomeClimate {
                has_precipitation,
                base_temperature,
            }]);

            let mut app = App::new();
            app.insert_resource(WeatherLevel {
                rain: 1.0,
                thunder: 0.0,
            })
            .insert_resource(roofs)
            .insert_resource(climates)
            .insert_resource(CameraWorldPosition(DVec3::new(8.0, 8.0, 8.0)))
            .init_resource::<ParticlePool>()
            .add_systems(Update, emit_water_and_rain_particles);
            for _ in 0..8 {
                app.update();
            }
            app.world().resource::<ParticlePool>().len()
        };

        assert!(run_case(true, true, 0.8) > 0);
        assert_eq!(run_case(false, true, 0.8), 0);
        assert_eq!(run_case(true, false, 2.0), 0);
        assert_eq!(run_case(true, true, 0.0), 0);
    }
}
