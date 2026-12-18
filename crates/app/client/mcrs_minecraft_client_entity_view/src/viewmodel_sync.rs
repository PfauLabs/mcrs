use bevy::prelude::*;
use glam::DVec3;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_client_column_cache::ColumnStore;
use mcrs_minecraft_client_local_player::SwingTrigger;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::{
    LocalMotion, LocalPlayerBody, LocalPlayerTick, PreviousPosition, eye_height,
};
use mcrs_minecraft_client_session::Player;
use mcrs_minecraft_client_world::GuiTick;
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_entity_visual::CameraMode;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_view::{EntitySlotSystems, PlayerModel, PlayerSkin};
use mcrs_minecraft_entity_visual::SyncedData;
use mcrs_minecraft_entity_visual_frame::EntityLight;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_gui_hud::HudVisibility;
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_model::case_links::CaseLinks;
use mcrs_minecraft_item_model::item_model_asset::{DisplayContext, HumanoidArm};
use mcrs_minecraft_item_model::item_model_bake::ItemModels;
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_stack::{Count, ItemStack, ItemTemplate, Kind, Patch};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_render_viewmodel::{
    ArmModel, EQUIP_RATE_PER_TICK, HandSide, HeldItemRender, HeldMapMode, ItemUsePose, ItemVertex,
    SWING_TICKS, SpecialQuad, SpecialVertex, ViewmodelState, append_baked_item_vertices,
    append_special_model_quads, append_special_vertices, should_show_viewmodel,
};
use mcrs_minecraft_volume::LightVolume;
use mcrs_voxel::BlockPos;

use crate::third_person_items::ThirdPersonItemsPlugin;

pub struct ViewmodelSyncPlugin;

impl Plugin for ViewmodelSyncPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SwingTrigger>()
            .init_resource::<ViewmodelState>()
            .init_resource::<ViewmodelMotion>()
            .add_plugins(ThirdPersonItemsPlugin)
            .add_systems(FixedUpdate, tick_viewmodel_motion.after(LocalPlayerTick))
            .add_systems(PostUpdate, sync_viewmodel_state.after(EntitySlotSystems));
    }
}

#[derive(Clone, Copy, Default)]
struct HandSwing {
    swinging: bool,
    tick: u32,
    progress: f32,
    previous: f32,
}

impl HandSwing {
    fn trigger(&mut self) {
        let duration = SWING_TICKS as u32;
        if !self.swinging || self.tick > duration / 2 || self.tick == 0 {
            if !self.swinging {
                self.previous = 0.0;
                self.progress = 0.0;
            }
            self.swinging = true;
            self.tick = 0;
        }
    }

    fn advance(&mut self) {
        self.previous = self.progress;
        let duration = SWING_TICKS as u32;
        if self.swinging {
            self.progress = (self.tick as f32 / SWING_TICKS).min(1.0);
            self.tick = self.tick.saturating_add(1);
            if self.tick > duration {
                self.tick = 0;
                self.swinging = false;
                self.progress = 0.0;
            }
        } else {
            self.tick = 0;
            self.progress = 0.0;
        }
    }

    fn frame(self, partial_tick: f32) -> f32 {
        let mut delta = self.progress - self.previous;
        if delta < 0.0 {
            delta += 1.0;
        }
        (self.previous + delta * partial_tick).clamp(0.0, 1.0)
    }
}

#[derive(Resource)]
struct ViewmodelMotion {
    main_swing: HandSwing,
    off_swing: HandSwing,
    main_equip: f32,
    prev_main_equip: f32,
    off_equip: f32,
    prev_off_equip: f32,
    walk_distance: f32,
    prev_walk_distance: f32,
    bob_strength: f32,
    prev_bob_strength: f32,
    pitch_bob: f32,
    prev_pitch_bob: f32,
    yaw_bob: f32,
    prev_yaw_bob: f32,
    bob_angles_initialized: bool,
    use_ticks: f32,
    prev_use_ticks: f32,
    last_selected: Option<u8>,
    last_main_kind: Option<Kind>,
    last_off_kind: Option<Kind>,
}

impl Default for ViewmodelMotion {
    fn default() -> Self {
        Self {
            main_swing: HandSwing::default(),
            off_swing: HandSwing::default(),
            main_equip: 1.0,
            prev_main_equip: 1.0,
            off_equip: 1.0,
            prev_off_equip: 1.0,
            walk_distance: 0.0,
            prev_walk_distance: 0.0,
            bob_strength: 0.0,
            prev_bob_strength: 0.0,
            pitch_bob: 0.0,
            prev_pitch_bob: 0.0,
            yaw_bob: 0.0,
            prev_yaw_bob: 0.0,
            bob_angles_initialized: false,
            use_ticks: 0.0,
            prev_use_ticks: 0.0,
            last_selected: None,
            last_main_kind: None,
            last_off_kind: None,
        }
    }
}

fn wrap_angle_delta(from_deg: f32, to_deg: f32) -> f32 {
    let mut delta = (to_deg - from_deg) % 360.0;
    if delta >= 180.0 {
        delta -= 360.0;
    } else if delta < -180.0 {
        delta += 360.0;
    }
    delta
}

fn kind_of(slot_entity: Option<Entity>, kinds: &Query<&Kind>) -> Option<Kind> {
    slot_entity.and_then(|entity| kinds.get(entity).ok().copied())
}

type ViewmodelMotionPlayer<'w, 's> = Query<
    'w,
    's,
    (
        &'static PhysicsTransform,
        &'static PreviousPosition,
        Option<&'static LocalMotion>,
        Option<&'static SyncedData>,
        Option<&'static Slots>,
        Option<&'static Selected>,
        Option<&'static AttackCounter>,
        Option<&'static AttributeInstances>,
    ),
    With<Player>,
>;

fn tick_viewmodel_motion(
    mut motion: ResMut<ViewmodelMotion>,
    mut swings: MessageReader<SwingTrigger>,
    tick: Option<Res<GuiTick>>,
    player: ViewmodelMotionPlayer<'_, '_>,
    kinds: Query<&Kind>,
) {
    for trigger in swings.read() {
        match trigger.hand {
            Hand::Main => motion.main_swing.trigger(),
            Hand::Off => motion.off_swing.trigger(),
        }
    }
    motion.main_swing.advance();
    motion.off_swing.advance();

    motion.prev_main_equip = motion.main_equip;
    motion.prev_off_equip = motion.off_equip;
    motion.prev_walk_distance = motion.walk_distance;
    motion.prev_bob_strength = motion.bob_strength;
    motion.prev_use_ticks = motion.use_ticks;

    let Ok((transform, previous, local_motion, synced, slots, selected, counter, attributes)) =
        player.single()
    else {
        return;
    };

    let delta = transform.translation - **previous;
    let raw_horizontal = delta.x.hypot(delta.z) as f32;
    let teleported = delta.length() > 2.0;
    let horizontal = if teleported { 0.0 } else { raw_horizontal };
    let swimming = local_motion.is_some_and(|local| local.0.swimming)
        || synced.is_some_and(SyncedData::is_swimming);
    let dying = synced.is_some_and(SyncedData::is_dying);
    let on_ground = local_motion.is_none_or(|local| {
        local.0.body.flags.on_ground && !local.0.flight0 && !local.0.body.in_water
    });
    if on_ground && !swimming && !dying {
        motion.walk_distance += horizontal * 0.6;
    }
    let target_bob = if on_ground && !swimming && !dying {
        horizontal.min(0.1)
    } else {
        0.0
    };
    motion.bob_strength += (target_bob - motion.bob_strength) * 0.4;

    let pitch = transform.rotation.pitch();
    let yaw = transform.rotation.yaw();
    if !motion.bob_angles_initialized || teleported {
        motion.pitch_bob = pitch;
        motion.prev_pitch_bob = pitch;
        motion.yaw_bob = yaw;
        motion.prev_yaw_bob = yaw;
        motion.bob_angles_initialized = true;
    } else {
        motion.prev_pitch_bob = motion.pitch_bob;
        motion.prev_yaw_bob = motion.yaw_bob;
        motion.pitch_bob += (pitch - motion.pitch_bob) * 0.5;
        motion.yaw_bob += wrap_angle_delta(motion.yaw_bob, yaw) * 0.5;
    }

    if synced.is_some_and(SyncedData::is_using_item) {
        motion.use_ticks += 1.0;
    } else {
        motion.use_ticks = 0.0;
        motion.prev_use_ticks = 0.0;
    }

    let current_slot = selected.map(|selected| selected.0);
    let main_kind = slots
        .zip(current_slot)
        .and_then(|(slots, index)| kind_of(slots.get(usize::from(index)), &kinds));
    let off_kind = slots.and_then(|slots| kind_of(slots.get(usize::from(OFF_HAND)), &kinds));

    let main_changed = motion.last_selected != current_slot || motion.last_main_kind != main_kind;
    let off_changed = motion.last_off_kind != off_kind;
    let attack_speed = attributes
        .and_then(|instances| instances.value(Attribute::AttackSpeed))
        .unwrap_or(4.0);
    let attack_scale = match (counter, tick.as_deref()) {
        (Some(counter), Some(tick)) => counter.strength(tick.0, attack_speed, 1.0),
        _ => 1.0,
    };
    if motion.last_selected.is_some() && main_changed {
        motion.main_equip = (motion.main_equip - EQUIP_RATE_PER_TICK).max(0.0);
    } else {
        let target = attack_scale * attack_scale * attack_scale;
        let step = (target - motion.main_equip).clamp(-EQUIP_RATE_PER_TICK, EQUIP_RATE_PER_TICK);
        motion.main_equip = (motion.main_equip + step).clamp(0.0, 1.0);
    }
    if motion.last_selected.is_some() && off_changed {
        motion.off_equip = (motion.off_equip - EQUIP_RATE_PER_TICK).max(0.0);
    } else {
        motion.off_equip = (motion.off_equip + EQUIP_RATE_PER_TICK).min(1.0);
    }
    motion.last_selected = current_slot;
    motion.last_main_kind = main_kind;
    motion.last_off_kind = off_kind;
}

fn stack_from_entity(
    stack_entity: Option<Entity>,
    stacks: &Query<(&Kind, &Count, &Patch)>,
    table: &ItemTable,
) -> Option<ItemStack> {
    let entity = stack_entity?;
    let (kind, count, patch) = stacks.get(entity).ok()?;
    let mut template = ItemTemplate::new(*kind, *count);
    *template.patch_mut() = patch.clone();
    Some(ItemStack::normalize(template, table.prototypes()))
}

fn item_use_pose(kind: Kind, using: bool) -> ItemUsePose {
    if !using {
        return ItemUsePose::None;
    }
    let id = kind.0;
    if id == Item::Bow.id().number() {
        ItemUsePose::Bow
    } else if id == Item::Crossbow.id().number() {
        ItemUsePose::Crossbow
    } else if id == Item::Shield.id().number() {
        ItemUsePose::Block
    } else if id == Item::Trident.id().number() {
        ItemUsePose::Trident
    } else if id == Item::Potion.id().number()
        || id == Item::MilkBucket.id().number()
        || id == Item::HoneyBottle.id().number()
        || id == Item::OminousBottle.id().number()
    {
        ItemUsePose::Drink
    } else {
        ItemUsePose::Eat
    }
}

pub const CROSSBOW_CHARGE_TICKS: u32 = 25;
pub const DEFAULT_USE_DURATION_TICKS: u32 = 72000;

#[must_use]
pub fn item_use_duration(kind: Kind) -> u32 {
    if kind.0 == Item::Crossbow.id().number() {
        CROSSBOW_CHARGE_TICKS
    } else {
        DEFAULT_USE_DURATION_TICKS
    }
}

fn is_filled_map(stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|stack| stack.kind().0 == Item::FilledMap.id().number())
}

fn bake_viewmodel_hand(
    stack: &ItemStack,
    display_context: DisplayContext,
    main_hand: HumanoidArm,
    using_item: bool,
    use_ticks: f32,
    item_models: &ItemModels,
    table: &ItemTable,
    registries: Option<&CurrentRegistries>,
    links: Option<&CaseLinks>,
) -> HeldItemRender {
    let view = StackWithTable::new(stack, table);
    let context = ItemModelContext::new(display_context)
        .with_main_hand(main_hand)
        .with_using(
            using_item,
            use_ticks.max(0.0) as u32,
            item_use_duration(stack.kind()),
        );
    let resolved = item_models.resolve_stack(
        view,
        registries.map(|registries| &**registries),
        links,
        context,
    );
    let mut items: Vec<ItemVertex> = Vec::new();
    let mut specials: Vec<SpecialVertex> = Vec::new();
    let mut special_quads: Vec<SpecialQuad> = Vec::new();
    let full_light = [240.0, 240.0];
    for layer in &resolved.layers {
        let Some(baked) = item_models.model(layer.model) else {
            continue;
        };
        let transform = baked.context_matrix(display_context);
        append_baked_item_vertices(
            &baked.quads,
            &layer.tints,
            transform,
            full_light,
            &mut items,
        );
    }
    for special in &resolved.specials {
        let display_xform = item_models
            .model(special.properties)
            .map_or(Mat4::IDENTITY, |props| {
                props.context_matrix(display_context)
            });
        special_quads.clear();
        append_special_model_quads(&special.model, &mut special_quads);
        let transform = display_xform * special.transform;
        append_special_vertices(&special_quads, transform, full_light, &mut specials);
    }
    HeldItemRender::Baked { items, specials }
}

fn sample_eye_light(columns: Option<&ColumnStore>, position: DVec3, eye: f32) -> (u8, u8) {
    let Some(columns) = columns else {
        return (0, 15);
    };
    let pos = (position + DVec3::Y * f64::from(eye)).floor().as_ivec3();
    let Ok(packed) = columns.light(BlockPos::new(pos.x, pos.y, pos.z)) else {
        return (0, 15);
    };
    (packed >> 4, packed & 0x0f)
}

#[derive(Clone, PartialEq)]
struct HandCacheKey {
    kind: Kind,
    count: Count,
    patch: Patch,
    using: bool,
    use_tick: u32,
}

impl HandCacheKey {
    fn from_parts(kind: Kind, count: Count, patch: &Patch, using: bool, use_tick: u32) -> Self {
        Self {
            kind,
            count,
            patch: patch.clone(),
            using,
            use_tick,
        }
    }

    fn matches(&self, kind: Kind, count: Count, patch: &Patch, using: bool, use_tick: u32) -> bool {
        self.kind == kind
            && self.count == count
            && self.using == using
            && self.use_tick == use_tick
            && self.patch == *patch
    }
}

fn slot_parts<'a>(
    slot_entity: Option<Entity>,
    stacks: &'a Query<(&Kind, &Count, &Patch)>,
) -> Option<(Kind, Count, &'a Patch)> {
    let entity = slot_entity?;
    let (kind, count, patch) = stacks.get(entity).ok()?;
    Some((*kind, *count, patch))
}

fn active_use_tick(kind: Option<Kind>, using: bool, use_ticks: f32) -> u32 {
    if !using {
        return 0;
    }
    let cap = kind.map_or(30, |kind| item_use_duration(kind).min(30));
    (use_ticks.max(0.0) as u32).min(cap)
}

fn cache_entry_matches(
    cached: Option<&HandCacheKey>,
    parts: Option<(Kind, Count, &Patch)>,
    using: bool,
    use_tick: u32,
) -> bool {
    match (cached, parts) {
        (None, None) => true,
        (Some(cached), Some((kind, count, patch))) => {
            cached.matches(kind, count, patch, using, use_tick)
        }
        _ => false,
    }
}

#[derive(Default)]
struct CachedHands {
    initialized: bool,
    main_key: Option<HandCacheKey>,
    off_key: Option<HandCacheKey>,
    models_ready: bool,
    skin_set: bool,
}

type LocalPlayerViewQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static PhysicsTransform,
        Option<&'static LocalMotion>,
        Option<&'static SyncedData>,
        Option<&'static PlayerGameMode>,
        Option<&'static Slots>,
        Option<&'static Selected>,
    ),
    With<Player>,
>;

type LocalBodyViewQuery<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static PlayerModel>,
        Option<Ref<'static, PlayerSkin>>,
        Option<&'static EntityLight>,
    ),
    With<LocalPlayerBody>,
>;

struct HandUseState {
    main_pose: ItemUsePose,
    off_pose: ItemUsePose,
    main_using: bool,
    off_using: bool,
    use_ticks: f32,
}

#[derive(Clone, Copy)]
struct ModelSources<'a> {
    item_models: Option<&'a ItemModels>,
    table: Option<&'a ItemTable>,
    registries: Option<&'a CurrentRegistries>,
    links: Option<&'a CaseLinks>,
}

fn update_animation_state(
    state: &mut ViewmodelState,
    motion: &ViewmodelMotion,
    transform: &PhysicsTransform,
    partial_tick: f32,
    view_bobbing: bool,
    use_state: &HandUseState,
) {
    state.animation.view_bobbing = view_bobbing;
    state.animation.walk_distance = motion.prev_walk_distance
        + (motion.walk_distance - motion.prev_walk_distance) * partial_tick;
    state.animation.bob_strength = if view_bobbing {
        motion.prev_bob_strength + (motion.bob_strength - motion.prev_bob_strength) * partial_tick
    } else {
        0.0
    };
    if motion.bob_angles_initialized {
        let pitch_bob =
            motion.prev_pitch_bob + (motion.pitch_bob - motion.prev_pitch_bob) * partial_tick;
        let yaw_bob = motion.prev_yaw_bob
            + wrap_angle_delta(motion.prev_yaw_bob, motion.yaw_bob) * partial_tick;
        state.animation.sway_pitch = (transform.rotation.pitch() - pitch_bob) * 0.1;
        state.animation.sway_yaw = wrap_angle_delta(yaw_bob, transform.rotation.yaw()) * 0.1;
    } else {
        state.animation.sway_pitch = 0.0;
        state.animation.sway_yaw = 0.0;
    }
    state.animation.main_swing_progress = motion.main_swing.frame(partial_tick);
    state.animation.off_swing_progress = motion.off_swing.frame(partial_tick);
    state.animation.main_equip_progress =
        motion.prev_main_equip + (motion.main_equip - motion.prev_main_equip) * partial_tick;
    state.animation.off_equip_progress =
        motion.prev_off_equip + (motion.off_equip - motion.prev_off_equip) * partial_tick;
    state.animation.main_use_pose = use_state.main_pose;
    state.animation.main_use_ticks = if use_state.main_using {
        use_state.use_ticks
    } else {
        0.0
    };
    state.animation.off_use_pose = use_state.off_pose;
    state.animation.off_use_ticks = if use_state.off_using {
        use_state.use_ticks
    } else {
        0.0
    };
}

fn rebuild_hand_meshes(
    state: &mut ViewmodelState,
    main_stack: Option<&ItemStack>,
    off_stack: Option<&ItemStack>,
    use_state: &HandUseState,
    sources: ModelSources<'_>,
) {
    let main_is_map = is_filled_map(main_stack);
    let off_is_map = is_filled_map(off_stack);
    let main_side = state.main_side;
    let off_side = match main_side {
        HandSide::Right => HandSide::Left,
        HandSide::Left => HandSide::Right,
    };
    let main_hand_proto = match main_side {
        HandSide::Right => HumanoidArm::Right,
        HandSide::Left => HumanoidArm::Left,
    };

    state.main_hand.render = if main_is_map {
        HeldItemRender::Map {
            mode: if off_stack.is_none() {
                HeldMapMode::TwoHanded
            } else {
                HeldMapMode::SingleHanded(main_side)
            },
        }
    } else if let (Some(stack), Some(item_models), Some(table)) =
        (main_stack, sources.item_models, sources.table)
    {
        let ctx = match main_side {
            HandSide::Right => DisplayContext::FirstpersonRighthand,
            HandSide::Left => DisplayContext::FirstpersonLefthand,
        };
        bake_viewmodel_hand(
            stack,
            ctx,
            main_hand_proto,
            use_state.main_using,
            use_state.use_ticks,
            item_models,
            table,
            sources.registries,
            sources.links,
        )
    } else {
        HeldItemRender::BareArm
    };

    state.off_hand.render = if off_is_map {
        HeldItemRender::Map {
            mode: HeldMapMode::SingleHanded(off_side),
        }
    } else if let (Some(stack), Some(item_models), Some(table)) =
        (off_stack, sources.item_models, sources.table)
    {
        let ctx = match off_side {
            HandSide::Right => DisplayContext::FirstpersonRighthand,
            HandSide::Left => DisplayContext::FirstpersonLefthand,
        };
        bake_viewmodel_hand(
            stack,
            ctx,
            main_hand_proto,
            use_state.off_using,
            use_state.use_ticks,
            item_models,
            table,
            sources.registries,
            sources.links,
        )
    } else {
        HeldItemRender::Empty
    };
    state.revision = state.revision.wrapping_add(1);
}

fn sync_body_skin_and_light(
    state: &mut ViewmodelState,
    cache: &mut CachedHands,
    body: &LocalBodyViewQuery<'_, '_>,
    columns: Option<&ColumnStore>,
    position: DVec3,
    eye: f32,
) {
    let mut sampled_light = None;
    if let Ok((model, skin, entity_light)) = body.single() {
        state.arm_model = match model {
            Some(PlayerModel::Slim) => ArmModel::Slim,
            _ => ArmModel::Wide,
        };
        if let Some(skin) = skin {
            if skin.is_changed() || !cache.skin_set {
                state.skin_rgba = Some(skin.0.rgba().to_vec());
                state.skin_revision = state.skin_revision.wrapping_add(1);
                cache.skin_set = true;
            }
        } else if cache.skin_set {
            state.skin_rgba = None;
            state.skin_revision = state.skin_revision.wrapping_add(1);
            cache.skin_set = false;
        }
        sampled_light = entity_light.map(|light| (light.block, light.sky));
    }

    let (block_light, sky_light) =
        sampled_light.unwrap_or_else(|| sample_eye_light(columns, position, eye));
    state.block_light = block_light;
    state.sky_light = sky_light;
}

type ViewmodelEnvResources<'w> = (
    Res<'w, ViewmodelMotion>,
    Res<'w, Time<Fixed>>,
    Option<Res<'w, CameraMode>>,
    Option<Res<'w, HudVisibility>>,
    Option<Res<'w, ClientOptions>>,
    Option<Res<'w, ColumnStore>>,
);

type ViewmodelAssetResources<'w> = (
    Option<Res<'w, ItemModels>>,
    Option<Res<'w, ItemTable>>,
    Option<Res<'w, CurrentRegistries>>,
    Option<Res<'w, CaseLinks>>,
);

fn sync_viewmodel_state(
    mut state: ResMut<ViewmodelState>,
    env: ViewmodelEnvResources<'_>,
    assets: ViewmodelAssetResources<'_>,
    player: LocalPlayerViewQuery<'_, '_>,
    body: LocalBodyViewQuery<'_, '_>,
    stacks: Query<(&Kind, &Count, &Patch)>,
    mut cache: Local<CachedHands>,
) {
    let (motion, time, camera_mode, hud, options, columns) = env;
    let (item_models, table, registries, links) = assets;
    let partial_tick = time.overstep_fraction();
    let first_person = camera_mode.is_none_or(|mode| mode.is_first_person());
    let hud_hidden = matches!(hud.as_deref(), Some(HudVisibility::Hidden));
    let view_bobbing = options.is_none_or(|options| options.view_bobbing);

    let Ok((transform, local_motion, synced, game_mode, slots, selected)) = player.single() else {
        if state.visible {
            state.visible = false;
            state.revision = state.revision.wrapping_add(1);
        }
        return;
    };

    let mode = game_mode.map(|mode| mode.0).unwrap_or_default();
    state.visible = should_show_viewmodel(first_person, mode, hud_hidden);
    sync_body_skin_and_light(
        &mut state,
        &mut cache,
        &body,
        columns.as_deref(),
        transform.translation,
        eye_height(local_motion),
    );

    let using = synced.is_some_and(SyncedData::is_using_item);
    let active_offhand = synced.is_some_and(|data| (data.living_flags & (1 << 1)) != 0);
    let main_using = using && !active_offhand;
    let off_using = using && active_offhand;
    let use_ticks =
        motion.prev_use_ticks + (motion.use_ticks - motion.prev_use_ticks) * partial_tick;

    let (main_slot, off_slot) = match (slots, selected) {
        (Some(slots), Some(selected)) => (
            slots.get(usize::from(selected.0)),
            slots.get(usize::from(OFF_HAND)),
        ),
        _ => (None, None),
    };
    let main_parts = slot_parts(main_slot, &stacks);
    let off_parts = slot_parts(off_slot, &stacks);

    let use_state = HandUseState {
        main_pose: main_parts.map_or(ItemUsePose::None, |(kind, _, _)| {
            item_use_pose(kind, main_using)
        }),
        off_pose: off_parts.map_or(ItemUsePose::None, |(kind, _, _)| {
            item_use_pose(kind, off_using)
        }),
        main_using,
        off_using,
        use_ticks,
    };
    update_animation_state(
        &mut state,
        &motion,
        transform,
        partial_tick,
        view_bobbing,
        &use_state,
    );

    let main_use_tick = active_use_tick(main_parts.map(|(k, _, _)| k), main_using, use_ticks);
    let off_use_tick = active_use_tick(off_parts.map(|(k, _, _)| k), off_using, use_ticks);
    let models_ready = item_models.is_some();
    if !cache.initialized
        || cache.models_ready != models_ready
        || !cache_entry_matches(
            cache.main_key.as_ref(),
            main_parts,
            main_using,
            main_use_tick,
        )
        || !cache_entry_matches(cache.off_key.as_ref(), off_parts, off_using, off_use_tick)
    {
        cache.initialized = true;
        cache.models_ready = models_ready;
        cache.main_key = main_parts.map(|(kind, count, patch)| {
            HandCacheKey::from_parts(kind, count, patch, main_using, main_use_tick)
        });
        cache.off_key = off_parts.map(|(kind, count, patch)| {
            HandCacheKey::from_parts(kind, count, patch, off_using, off_use_tick)
        });
        let (main_stack, off_stack) = match table.as_deref() {
            Some(table) => (
                stack_from_entity(main_slot, &stacks, table),
                stack_from_entity(off_slot, &stacks, table),
            ),
            None => (None, None),
        };
        rebuild_hand_meshes(
            &mut state,
            main_stack.as_ref(),
            off_stack.as_ref(),
            &use_state,
            ModelSources {
                item_models: item_models.as_deref(),
                table: table.as_deref(),
                registries: registries.as_deref(),
                links: links.as_deref(),
            },
        );
    }
}
