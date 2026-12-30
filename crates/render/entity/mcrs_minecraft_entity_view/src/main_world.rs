use std::collections::HashSet;

use bevy::ecs::query::QueryItem;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_entity_animation::{
    EntityAnimation, EntityProperties, Pose, QuerySource, ScopeRate,
};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{CustomName, OnFire, ShownHealth};
use mcrs_minecraft_entity_visual::{
    ClientEntity, DrawnAt, DrawnAtChanged, DrawnAtQuery, DrawnAtRow, EntityForm, EntityFormQuery,
    EntityFormRow, Equipment, EquippableAsset, HURT_TICKS, KindData, KindTicks, Living, Motion,
    PlayerPoseTicks, TickRun, entity_box, walk::WalkFrame,
};
use mcrs_minecraft_entity_visual_frame::{
    ArmSwing, EntityLight, FrameValues, InWater, RenderInputs, RenderInputsQuery,
    RenderStateChanged, SleepingBed, TickVelocity, WardenEvents, draws_fire, is_upside_down,
};
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_equipment::Equippable;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_motion_state::{Age, OnGround, Rotation};
use mcrs_minecraft_pose::Pose as DataPose;
use mcrs_minecraft_render_controller::{RenderQuery, TextureChoice};
use mcrs_molang::{Value, string_hash};
use mcrs_molang_vm::ScalarVm;

use crate::entity_assets::{EntityAssets, TickProperties};
use crate::entity_views::EntityViews;
use crate::frame_posed::FramePosed;
use crate::game_look::GameLook;
use crate::player_skin::{PlayerModel, SkinSlot};
use crate::slot_upload::{Freshness, SlotArena};
use mcrs_minecraft_entity_library::{
    CULL_FULL_RIG_ONLY, CULL_VALID, CullRecord, FrameQueries, InputFrame, MAX_LAYERS, STATE_BABY,
    STATE_DYING, STATE_STOPPED, TickRecord, VariantInfo, f16_up, input_record,
};

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntitySlot {
    pub slot: u32,
    pub definition: u16,
}

#[derive(Component, Clone, Debug)]
pub struct CpuAnimation(pub EntityAnimation);

#[derive(Component, Clone, Debug)]
pub(crate) struct LayerScripts(EntityAnimation);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameAnimated;

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct RecordedClips(pub Vec<RecordedClip>);

#[derive(Clone, Debug, PartialEq)]
pub struct RecordedClip {
    pub entry: String,
    pub elapsed_ticks: f32,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityClock {
    pub tick: u32,
    pub partial_tick: f32,
}

#[derive(Resource, Default)]
pub(crate) struct EntityVm {
    vm: ScalarVm,
    pose: Pose,
    record: Vec<f32>,
}

const MOVEMENT_MARGIN: f32 = 0.25;
const BOX_MARGIN: f64 = 0.5;
const EMPTY_BOX_REACH: DVec3 = DVec3::splat(2.0);
const BURIED_WARDEN_REACH: Vec3 = Vec3::new(3.25, 5.0, 3.25);
const NEVER_HURT: f32 = -1.0e9;

pub(crate) fn advance_clock(mut clock: ResMut<EntityClock>) {
    clock.tick = clock.tick.wrapping_add(1);
}

pub(crate) fn frame_clock(time: Res<Time<Fixed>>, mut clock: ResMut<EntityClock>) {
    let partial = time.overstep_fraction().clamp(0.0, 1.0);
    if clock.partial_tick != partial {
        clock.partial_tick = partial;
    }
}

pub(crate) fn assign_slots(
    mut commands: Commands,
    assets: Res<EntityAssets>,
    mut arena: ResMut<SlotArena>,
    entities: Query<(Entity, &EntityType), (With<ClientEntity>, Without<EntitySlot>)>,
    mut undrawn: Local<HashSet<EntityType>>,
) {
    let input_values = assets.library.input_values();
    if arena.input_values() != input_values {
        arena.set_input_values(input_values);
    }
    for (entity, kind) in &entities {
        let Some(&definition) = assets.kinds.get(kind) else {
            if undrawn.insert(*kind) {
                warn!(
                    "{} has no entity definition: its entities are not drawn",
                    kind.as_static_str()
                );
            }
            continue;
        };
        let slot = arena.allocate();
        commands.entity(entity).insert(EntitySlot {
            slot,
            definition: definition as u16,
        });
    }
}

pub(crate) fn add_animation(
    added: On<Add<EntitySlot>>,
    mut commands: Commands,
    assets: Option<Res<EntityAssets>>,
    slots: Query<(&EntitySlot, &ClientEntity)>,
) {
    let (Some(assets), Ok((slot, client))) = (assets, slots.get(added.entity)) else {
        return;
    };
    let definition = usize::from(slot.definition);
    let tables = assets.library.definitions.get(definition);
    if let (Some(tables), Some(entry)) = (tables, assets.pack.entities.get(definition)) {
        let mut entity = commands.entity(added.entity);
        let animation =
            EntityAnimation::new(&entry.rig, u64::from(client.network_id.cast_unsigned()));
        if tables.pace == ScopeRate::Change {
            entity.insert(LayerScripts(animation));
            return;
        }
        entity.insert(CpuAnimation(animation));
        if tables.pace == ScopeRate::Frame {
            entity.insert(FrameAnimated);
        }
    }
}

pub(crate) fn release_slot(
    removed: On<Remove<EntitySlot>>,
    slots: Query<&EntitySlot>,
    mut arena: ResMut<SlotArena>,
) {
    if let Ok(slot) = slots.get(removed.entity) {
        arena.release(slot.slot);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Facing {
    body_yaw: f32,
    head_yaw: f32,
    walk_position: f32,
    walk_speed: f32,
}

impl Facing {
    fn of(rotation: Rotation, living: Option<&Living>, dying: bool, frame: Option<f32>) -> Self {
        match living {
            Some(living) => {
                let (body_yaw, head_yaw) =
                    frame.map_or((living.body_yaw, living.head_yaw), |partial_tick| {
                        (
                            living.body_yaw_at(partial_tick),
                            living.head_yaw_at(partial_tick),
                        )
                    });
                let walk = match frame {
                    _ if dying => WalkFrame::default(),
                    Some(partial_tick) => living.walk.frame(partial_tick),
                    None => WalkFrame {
                        position: living.walk.position * living.walk.scale,
                        speed: living.walk.speed.current,
                    },
                };
                Self {
                    body_yaw,
                    head_yaw,
                    walk_position: walk.position,
                    walk_speed: walk.speed,
                }
            }
            None => Self {
                body_yaw: rotation.yaw(),
                head_yaw: rotation.yaw(),
                ..Self::default()
            },
        }
    }
}

type TickInputs = (
    Ref<'static, EntitySlot>,
    &'static EntityType,
    DrawnAtQuery,
    &'static Age,
    Option<&'static Living>,
    (
        Option<&'static ShownHealth>,
        EntityFormQuery,
        &'static KindTicks,
    ),
    (Option<&'static OnFire>, Option<&'static CustomName>),
    Option<&'static EntityLight>,
    Option<&'static EntityViews>,
    Has<FramePosed>,
    &'static TickRun,
);

type TickChanged = Or<(
    Changed<TickRun>,
    DrawnAtChanged,
    Changed<Living>,
    Changed<Age>,
    Changed<KindData>,
    Changed<KindTicks>,
    RenderStateChanged,
    Changed<EntityLight>,
    Changed<EntityViews>,
    Added<EntitySlot>,
)>;

fn extra_culling_radius(kind: EntityType, pose: DataPose) -> f32 {
    match (kind, pose) {
        (EntityType::Warden, DataPose::Emerging | DataPose::Digging) => {
            BURIED_WARDEN_REACH.length()
        }
        _ => 0.0,
    }
}

fn grown_box_radius(kind: EntityType, form: EntityForm, ticks: &KindTicks) -> f32 {
    let size = entity_box(kind, form, ticks, DVec3::ZERO);
    let extent = size.max - size.min;
    let farthest_corner = if extent.cmpgt(DVec3::ZERO).all() {
        size.min.abs().max(size.max.abs()) + BOX_MARGIN
    } else {
        EMPTY_BOX_REACH
    };
    farthest_corner.length() as f32
}

fn write_entity_tick(
    clock: EntityClock,
    assets: &EntityAssets,
    arena: &mut SlotArena,
    (
        slot,
        &kind,
        drawn_at,
        age,
        living,
        (health, form, ticks),
        (on_fire, name),
        light,
        views,
        posed,
        run,
    ): (
        Ref<EntitySlot>,
        &EntityType,
        DrawnAtRow<'_>,
        &Age,
        Option<&Living>,
        (Option<&ShownHealth>, EntityFormRow, &KindTicks),
        (Option<&OnFire>, Option<&CustomName>),
        Option<&EntityLight>,
        Option<&EntityViews>,
        bool,
        &TickRun,
    ),
) {
    let DrawnAt(transform) = drawn_at.into();
    let position = transform.translation;
    let block = position.floor();
    let fraction = ((position - block) * 65536.0)
        .as_uvec3()
        .min(glam::UVec3::splat(65535));
    let dying = health.copied().unwrap_or_default().is_dying();
    let frame = posed.then(|| run.partial_tick(clock.partial_tick));
    let facing = Facing::of(transform.rotation, living, dying, frame);
    let pitch = (transform.rotation.pitch() / 180.0 * 32767.0)
        .round()
        .clamp(-32767.0, 32767.0) as i16;
    let block = block.as_ivec3();
    let record = TickRecord {
        block: block.to_array(),
        fraction: [fraction.x as u16, fraction.y as u16, fraction.z as u16],
        body_yaw: TickRecord::turn_from_degrees(facing.body_yaw),
        head_yaw: TickRecord::turn_from_degrees(facing.head_yaw),
        pitch,
        walk_position: facing.walk_position.to_bits(),
        walk_speed: facing.walk_speed.to_bits(),
    };
    let freshness = if slot.is_added() {
        Freshness::Fresh
    } else if posed {
        Freshness::Posed
    } else {
        Freshness::Carried
    };
    arena.write_tick(slot.slot, age.get(), record, freshness);

    let Some(mut state) = arena.state(slot.slot).copied() else {
        return;
    };
    let form = EntityForm::from(form);
    let bounds_radius = assets
        .bounds_radii
        .get(usize::from(slot.definition))
        .copied()
        .unwrap_or(1.0)
        .max(extra_culling_radius(kind, form.pose))
        * state.drawn_scale();
    let radius = bounds_radius.max(grown_box_radius(kind, form, ticks)) + MOVEMENT_MARGIN;
    let death_time = living.map_or(0, |living| living.death_time);
    arena.write_cull(
        slot.slot,
        CullRecord {
            block: block.to_array(),
            radius: f16_up(radius),
            flags: CULL_VALID
                | views.copied().unwrap_or(EntityViews::WORLD).cull_flags()
                | if death_time > 0 || is_upside_down(name) {
                    CULL_FULL_RIG_ONLY
                } else {
                    0
                },
        },
    );

    let age_now = age.get() as i32;
    state.hurt_start = match living {
        Some(living) if living.hurt_time > 0 => {
            (age_now - (HURT_TICKS as i32 - living.hurt_time as i32)) as f32
        }
        _ => NEVER_HURT,
    };
    match run {
        TickRun::Ticks => {
            state.flags &= !STATE_STOPPED;
            state.clock_offset = clock.tick as i32 - age_now;
        }
        TickRun::Stopped => {
            state.flags |= STATE_STOPPED;
            state.clock_offset = -age_now;
        }
    }
    if death_time > 0 {
        state.flags |= STATE_DYING;
        state.death_start = (age_now - death_time as i32) as f32;
    } else {
        state.flags &= !STATE_DYING;
    }
    let light = light.copied().unwrap_or(EntityLight::OPEN_SKY);
    state.sky_light = light.sky.min(15);
    state.block_light = if draws_fire(kind, on_fire.is_some_and(|on_fire| on_fire.0)) {
        15
    } else {
        light.block.min(15)
    };
    arena.write_state(slot.slot, state);
}

pub(crate) fn write_ticks(
    clock: Res<EntityClock>,
    assets: Res<EntityAssets>,
    mut arena: ResMut<SlotArena>,
    entities: Query<TickInputs, Or<(TickChanged, With<FramePosed>)>>,
) {
    for entity in &entities {
        write_entity_tick(*clock, &assets, &mut arena, entity);
    }
}

fn equipment_asset(
    equipment: Option<&Equipment>,
    slot: EquipmentSlot,
    items: Option<&ItemTable>,
) -> Option<String> {
    match equipment?.asset(slot) {
        EquippableAsset::None => None,
        EquippableAsset::Patched(asset) => Some(asset.to_string()),
        EquippableAsset::ItemDefault(item) => {
            let template = ItemTemplate::new(Kind(item.number()), Count::ONE);
            let stack = StackWithTable::of_template(&template, items?);
            let equippable: Equippable<'_> = stack.get()?;
            equippable.asset_id.as_ref().map(ToString::to_string)
        }
    }
}

fn equipment_texture(
    assets: &EntityAssets,
    equipment: Option<&Equipment>,
    items: Option<&ItemTable>,
    slot: &str,
    layer: &str,
) -> Value {
    let asset = slot
        .parse::<EquipmentSlot>()
        .ok()
        .and_then(|slot| equipment_asset(equipment, slot, items));
    let texture = asset.and_then(|asset| assets.equipment_texture(asset, layer.to_owned()));
    Value::String(string_hash(texture.unwrap_or("")))
}

type LayerInputs = (
    Entity,
    &'static EntitySlot,
    Option<&'static PlayerModel>,
    Option<&'static SkinSlot>,
    Option<&'static EntityProperties>,
    &'static TickRun,
    RenderInputsQuery,
);

fn tick_age(run: &TickRun, age: &Age) -> Option<u32> {
    (*run == TickRun::Ticks).then(|| age.get())
}

struct LayerWriters<'a, 'w, 's> {
    assets: &'a EntityAssets,
    items: Option<&'a ItemTable>,
    vm: &'a mut ScalarVm,
    scripts: Query<'w, 's, &'static mut LayerScripts>,
    arena: &'a mut SlotArena,
    written_properties: &'a mut Vec<Option<u64>>,
}

fn frame_queries<'a>(
    assets: &EntityAssets,
    frame: &'a FrameValues,
    variant: Option<VariantInfo>,
    properties: TickProperties<'a>,
) -> FrameQueries<'a> {
    FrameQueries {
        frame,
        variant: variant.map(|variant| variant.entry(frame.baby)),
        properties: properties.held,
        climate: assets.pack.climate,
        age: properties.age,
    }
}

fn write_entity_layers(
    writers: &mut LayerWriters<'_, '_, '_>,
    (row, slot, model, skin, properties, run, inputs): QueryItem<'_, '_, LayerInputs>,
    animation: Option<&mut EntityAnimation>,
) {
    let assets = writers.assets;
    let inputs = RenderInputs::from(inputs);
    let (Some(entity), Some(tables)) = (
        assets.pack.entities.get(usize::from(slot.definition)),
        assets.library.definitions.get(usize::from(slot.definition)),
    ) else {
        return;
    };
    let variant = assets.variant(*inputs.kind, inputs.variant);
    let look = GameLook::of(*inputs.kind, variant, model.copied(), skin.copied());
    let frame = inputs.frame(1.0);
    let properties = TickProperties {
        held: properties,
        age: tick_age(run, inputs.age),
    };
    let source = frame_queries(assets, &frame, variant, properties);
    let vm = &mut *writers.vm;
    let animation = if let Some(animation) = animation {
        animation
    } else if let Ok(scripts) = writers.scripts.get_mut(row) {
        let scripts = &mut scripts.into_inner().0;
        scripts.update_scripts(&entity.rig, vm, frame.clock, &source);
        scripts
    } else {
        return;
    };
    let script_scale = animation.scale().x;
    let mut choices = entity
        .controllers
        .evaluate(vm, animation, |query| match query {
            RenderQuery::Entity(query) => source.query(*query),
            RenderQuery::EquipmentTexture { slot, layer } => Some(equipment_texture(
                assets,
                inputs.equipment,
                writers.items,
                slot,
                layer,
            )),
        });
    for choice in &mut choices {
        choice.geometry = look.geometry(entity, choice.geometry);
    }
    let Some(mut state) = writers.arena.state(slot.slot).copied() else {
        return;
    };
    state.definition = slot.definition;
    state.layer_mask = 0;
    state.layers = [[0; 2]; MAX_LAYERS];
    state.hidden = [0; MAX_LAYERS];
    let drawn = choices.iter().filter(|choice| tables.draws(choice));
    for (layer, choice) in drawn.take(MAX_LAYERS).enumerate() {
        let Some(Some(model)) = tables.models.get(choice.geometry) else {
            continue;
        };
        let texture = match choice.texture {
            TextureChoice::Identifier(hash) => assets.texture(hash),
            TextureChoice::Named(short) => look.texture(assets, slot.definition, short),
        };
        if let Some(target) = state.layers.get_mut(layer) {
            *target = [*model, texture];
        }
        if let Some(hidden) = state.hidden.get_mut(layer) {
            *hidden = tables.hidden_mask(choice);
        }
        state.layer_mask |= 1 << layer;
    }
    let baby = inputs.form.baby.0;
    state.flags = (state.flags & !STATE_BABY) | if baby { STATE_BABY } else { 0 };
    let base_scale = if baby { tables.baby_scale } else { 1.0 };
    state.scale = f16_up((inputs.form.scale.0 as f32 * base_scale * script_scale).max(0.0));
    state.input = u32::MAX;
    if tables
        .program
        .as_ref()
        .is_ok_and(|program| program.inputs.is_used())
    {
        state.input = slot.slot;
    }
    writers.arena.write_state(slot.slot, state);
    if let Some(read) = assets.layer_properties(slot.definition, properties) {
        let at = slot.slot as usize;
        if writers.written_properties.len() <= at {
            writers.written_properties.resize(at + 1, None);
        }
        if let Some(written) = writers.written_properties.get_mut(at) {
            *written = Some(read);
        }
    }
}

pub(crate) fn write_layers(
    assets: Res<EntityAssets>,
    items: Option<Res<ItemTable>>,
    mut vm: ResMut<EntityVm>,
    mut arena: ResMut<SlotArena>,
    mut last_generation: Local<Option<u32>>,
    mut removed_models: RemovedComponents<PlayerModel>,
    mut removed_slots: RemovedComponents<SkinSlot>,
    changed: Query<
        LayerInputs,
        Or<(
            RenderStateChanged,
            Changed<Equipment>,
            Added<EntitySlot>,
            Changed<PlayerModel>,
            Changed<SkinSlot>,
        )>,
    >,
    holds_properties: Query<
        LayerInputs,
        (
            With<EntityProperties>,
            Or<(Changed<EntityProperties>, Changed<Age>, Changed<TickRun>)>,
        ),
    >,
    mut removed_properties: RemovedComponents<EntityProperties>,
    mut written_properties: Local<Vec<Option<u64>>>,
    all: Query<LayerInputs>,
    mut animations: Query<(Entity, &mut CpuAnimation)>,
    scripts: Query<&'static mut LayerScripts>,
) {
    let rebuilt = *last_generation != Some(assets.generation);
    *last_generation = Some(assets.generation);
    let mut writers = LayerWriters {
        assets: &assets,
        items: items.as_deref(),
        vm: &mut vm.vm,
        scripts,
        arena: &mut arena,
        written_properties: &mut written_properties,
    };
    if rebuilt {
        for row in &all {
            write_entity_layers(&mut writers, row, animation_of(&mut animations, row.0));
        }
    } else {
        for (entity, mut animation) in &mut animations {
            if !animation.is_changed() {
                continue;
            }
            let Ok(row) = all.get(entity) else {
                continue;
            };
            let Some(read) = assets.pack.entities.get(usize::from(row.1.definition)) else {
                continue;
            };
            let animation = &mut animation.bypass_change_detection().0;
            if animation.observe_change(read.controllers.variables()) && !changed.contains(entity) {
                write_entity_layers(&mut writers, row, Some(animation));
            }
        }
        for row in &changed {
            write_entity_layers(&mut writers, row, animation_of(&mut animations, row.0));
        }
        let removed = removed_models
            .read()
            .chain(removed_slots.read())
            .chain(removed_properties.read());
        for entity in removed {
            if !changed.contains(entity)
                && let Ok(row) = all.get(entity)
            {
                write_entity_layers(&mut writers, row, animation_of(&mut animations, entity));
            }
        }
        for row in &holds_properties {
            let (entity, slot, _, _, properties, run, (_, _, _, age, ..)) = row;
            let read = assets.layer_properties(
                slot.definition,
                TickProperties {
                    held: properties,
                    age: tick_age(run, age),
                },
            );
            let written = writers.written_properties.get(slot.slot as usize);
            if read.is_some() && written != Some(&read) {
                write_entity_layers(&mut writers, row, animation_of(&mut animations, entity));
            }
        }
    }
}

fn animation_of<'a>(
    animations: &'a mut Query<(Entity, &mut CpuAnimation)>,
    entity: Entity,
) -> Option<&'a mut EntityAnimation> {
    let (_, animation) = animations.get_mut(entity).ok()?;
    Some(&mut animation.into_inner().0)
}

type InputRows = (
    Entity,
    &'static EntitySlot,
    &'static mut CpuAnimation,
    Option<&'static RecordedClips>,
    &'static TickRun,
    Option<&'static EntityProperties>,
    RenderInputsQuery,
);

type InputChanged = Or<(
    Added<EntitySlot>,
    Changed<TickRun>,
    Or<(
        DrawnAtChanged,
        Changed<Motion>,
        Changed<InWater>,
        Changed<OnGround>,
        RenderStateChanged,
    )>,
    Changed<Age>,
    Changed<Living>,
    Changed<Equipment>,
    Changed<RecordedClips>,
    Changed<PlayerPoseTicks>,
    Changed<TickVelocity>,
    Changed<SleepingBed>,
    Changed<PlayerModel>,
    Changed<EntityProperties>,
    Changed<ArmSwing>,
    Changed<WardenEvents>,
)>;

type FramePaced = Or<(With<FrameAnimated>, With<RecordedClips>)>;
type TickPaced = (Without<FrameAnimated>, Without<RecordedClips>);

struct AnimationWriters<'a> {
    assets: &'a EntityAssets,
    clock: EntityClock,
    vm: &'a mut ScalarVm,
}

fn update_animation(
    writers: &mut AnimationWriters<'_>,
    (_, slot, mut animation, recorded, run, properties, inputs): QueryItem<'_, '_, InputRows>,
) {
    let assets = writers.assets;
    let Some(entity) = assets.pack.entities.get(usize::from(slot.definition)) else {
        return;
    };
    let inputs = RenderInputs::from(inputs);
    let frame = inputs.frame(run.partial_tick(writers.clock.partial_tick));
    let variant = assets.variant(*inputs.kind, inputs.variant);
    let properties = TickProperties {
        held: properties,
        age: tick_age(run, inputs.age),
    };
    let source = frame_queries(assets, &frame, variant, properties);
    animation
        .0
        .update(&entity.rig, writers.vm, frame.clock, &source);
    for clip in recorded.iter().flat_map(|recorded| &recorded.0) {
        if let Some(entry) = entity.rig.entry(&clip.entry) {
            animation.0.set_weight(entry, 1.0);
            animation
                .0
                .set_time(&entity.rig, entry, clip.elapsed_ticks / 20.0);
        }
    }
}

pub(crate) fn update_animations(
    assets: Res<EntityAssets>,
    clock: Res<EntityClock>,
    mut vm: ResMut<EntityVm>,
    mut last_generation: Local<Option<u32>>,
    dirty_frame: Query<(), (FramePaced, InputChanged)>,
    mut removed_properties: RemovedComponents<EntityProperties>,
    mut queries: ParamSet<(
        Query<InputRows, FramePaced>,
        Query<InputRows, (TickPaced, InputChanged)>,
        Query<InputRows, TickPaced>,
    )>,
) {
    let rebuilt = *last_generation != Some(assets.generation);
    *last_generation = Some(assets.generation);
    let mut writers = AnimationWriters {
        assets: &assets,
        clock: *clock,
        vm: &mut vm.vm,
    };
    for row in &mut queries.p0() {
        if rebuilt
            || *row.4 == TickRun::Ticks
            || row.2.0.is_unsettled()
            || dirty_frame.contains(row.0)
        {
            update_animation(&mut writers, row);
        }
    }
    if rebuilt {
        for row in &mut queries.p2() {
            update_animation(&mut writers, row);
        }
    } else {
        for row in &mut queries.p1() {
            update_animation(&mut writers, row);
        }
    }
    for entity in removed_properties.read() {
        if let Ok(row) = queries.p0().get_mut(entity) {
            if !row.2.is_changed() {
                update_animation(&mut writers, row);
            }
        } else if let Ok(row) = queries.p2().get_mut(entity)
            && !row.2.is_changed()
        {
            update_animation(&mut writers, row);
        }
    }
}

pub(crate) fn write_inputs(
    assets: Res<EntityAssets>,
    clock: Res<EntityClock>,
    mut vm: ResMut<EntityVm>,
    mut arena: ResMut<SlotArena>,
    mut updated: Query<(&EntitySlot, &mut CpuAnimation, &TickRun, &Age), Changed<CpuAnimation>>,
) {
    let EntityVm { vm, pose, record } = &mut *vm;
    for (slot, mut animation, run, age) in &mut updated {
        let definition = usize::from(slot.definition);
        let (Some(entity), Some(tables), Some(state)) = (
            assets.pack.entities.get(definition),
            assets.library.definitions.get(definition),
            arena.state(slot.slot).copied(),
        ) else {
            continue;
        };
        let Ok(program) = &tables.program else {
            continue;
        };
        if !program.inputs.is_used() {
            continue;
        }
        input_record(
            InputFrame {
                layout: &program.inputs,
                rig: &entity.rig,
                state: &state,
                clock: age.get() as f32 + run.partial_tick(clock.partial_tick),
            },
            &mut animation.bypass_change_detection().0,
            vm,
            pose,
            record,
        );
        arena.write_input(slot.slot, record);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;
    use mcrs_minecraft_entity_animation::{PropertyDeclarations, PropertyKind};
    use mcrs_molang::Literal;

    use super::*;
    use crate::slot_upload::{SCATTER_FRESH, SlotUpload};
    use crate::test_entity::living_entity;
    use crate::{EntityPasses, EntityViewPlugin};
    use mcrs_minecraft_entity_library::{CULL_VIEWS_SHIFT, StateRecord};
    use mcrs_minecraft_entity_library::{EntityPack, TextureImage};
    use mcrs_minecraft_entity_value::{
        Baby, EntityScale, FallFlying, Invisible, PlayerSprinting, ShiftKey, SpinAttacking,
        Swimming, UsingItem,
    };
    use mcrs_minecraft_item::Text;
    use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
    use mcrs_minecraft_pose::Pose;

    #[test]
    fn the_cull_record_holds_the_views_and_a_frame_posed_entity_writes_fresh_ticks() {
        let mut app = test_app(EntityPack::corpus().unwrap().clone());
        let world = app.world_mut().spawn(living_entity(EntityType::Pig)).id();
        let figure = app
            .world_mut()
            .spawn((
                living_entity(EntityType::Pig),
                EntityViews::FIGURE,
                FramePosed,
            ))
            .id();
        app.update();
        let slot = |app: &App, entity| app.world().get::<EntitySlot>(entity).unwrap().slot;
        let views = |app: &App, entity| {
            let cull = app.world().resource::<SlotArena>().cull(slot(app, entity));
            cull.map(|cull| cull.flags >> CULL_VIEWS_SHIFT)
        };
        assert_eq!(
            views(&app, world),
            Some(1),
            "no EntityViews is the world view"
        );
        assert_eq!(views(&app, figure), Some(2));

        app.world_mut().resource_mut::<SlotArena>().take_upload();
        for entity in [world, figure] {
            let mut transform = app.world_mut().get_mut::<PhysicsTransform>(entity).unwrap();
            transform.translation.x += 1.0;
        }
        app.update();
        let upload = app.world_mut().resource_mut::<SlotArena>().take_upload();
        let fresh = |entity| {
            let slot = slot(&app, entity);
            let entry = upload.ticks.iter().find(|entry| entry.slot == slot);
            entry.map(|entry| entry.tick & SCATTER_FRESH != 0)
        };
        assert_eq!(fresh(world), Some(false));
        assert_eq!(
            fresh(figure),
            Some(true),
            "a frame-posed tick record is fresh"
        );
        app.update();
        let upload = app.world_mut().resource_mut::<SlotArena>().take_upload();
        assert!(
            upload.ticks.is_empty(),
            "an equal record is not written again"
        );
    }

    #[test]
    fn the_hurt_start_ends_with_the_hurt_time() {
        let mut app = test_app(EntityPack::corpus().unwrap().clone());
        let pig = app.world_mut().spawn(living_entity(EntityType::Pig)).id();
        app.world_mut().entity_mut(pig).insert(Age::new(40));
        for (hurt_time, expected) in [(HURT_TICKS, 40.0), (4, 34.0), (0, NEVER_HURT)] {
            app.world_mut().get_mut::<Living>(pig).unwrap().hurt_time = hurt_time;
            app.update();
            let slot = app.world().get::<EntitySlot>(pig).unwrap().slot;
            let state = app.world().resource::<SlotArena>().state(slot).unwrap();
            assert_eq!(state.hurt_start, expected, "hurt time {hurt_time}");
        }
    }

    fn white_texture() -> TextureImage {
        TextureImage {
            identifier: "test:white".into(),
            width: std::num::NonZero::new(16).unwrap(),
            height: 16,
            rgba: vec![255; 16 * 16 * 4],
        }
    }

    fn test_app(pack: EntityPack) -> App {
        let mut assets = EntityAssets::default();
        assets.add_pack(pack, vec![white_texture()], 2048);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, EntityViewPlugin))
            .insert_resource(assets)
            .insert_resource(Time::<Fixed>::from_hz(20.0))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(7)));
        app.finish();
        app.insert_resource(EntityPasses(true));
        app
    }

    fn pig_pack(
        animations: &str,
        texture: &str,
        files: &[(&str, &str)],
        properties: &PropertyDeclarations,
    ) -> EntityPack {
        const GEOMETRY: &str = r#"{"format_version": "1.12.0", "minecraft:geometry": [{
            "description": {"identifier": "geometry.test", "texture_width": 16, "texture_height": 16},
            "bones": [{"name": "body", "pivot": [0, 0, 0],
                "cubes": [{"origin": [0, 0, 0], "size": [1, 1, 1], "uv": [0, 0]}]}]}]}"#;
        let entity = format!(
            r#"{{"minecraft:client_entity": {{"description": {{"identifier": "minecraft:pig",
            "geometry": {{"default": "geometry.test"}}, "textures": {{"default": "test"}}, {animations}
            "render_controllers": ["controller.render.test"]}}}}}}"#
        );
        let render = format!(
            r#"{{"render_controllers": {{"controller.render.test": {{
            "geometry": "Geometry.default", "textures": ["{texture}"]}}}}}}"#
        );
        let shared = [
            ("entity/pig.entity.json", entity.as_str()),
            ("models/test.json", GEOMETRY),
            ("render_controllers/test.json", render.as_str()),
        ];
        let pack = EntityPack::load(shared.into_iter().chain(files.iter().copied()), properties);
        assert!(pack.diagnostics.is_empty(), "{:?}", pack.diagnostics);
        pack
    }

    fn spinner_pack(rotation: &str) -> EntityPack {
        let animations = format!(
            r#"{{"format_version": "1.8.0", "animations": {{"animation.spinner.spin": {{
            "loop": true, "bones": {{"body": {{"rotation": ["{rotation}", 0, 0]}}}}}}}}}}"#
        );
        pig_pack(
            r#""animations": {"spin": "animation.spinner.spin"},
            "scripts": {"initialize": ["v.speed = 90;"], "animate": ["spin"]},"#,
            "Texture.default",
            &[("animations/spinner.json", &animations)],
            &PropertyDeclarations::default(),
        )
    }

    fn uploaded_inputs(app: &mut App) -> Vec<f32> {
        let upload = app.world_mut().resource_mut::<SlotArena>().take_upload();
        let ranges = upload.inputs.into_iter();
        ranges.flat_map(|range| range.records).collect()
    }

    fn evaluates_in_next_frame(app: &mut App, entity: Entity) -> bool {
        let evaluated = |app: &App| {
            let entity = app.world().entity(entity);
            entity.get_change_ticks::<CpuAnimation>().unwrap().changed
        };
        let partial = |app: &App| app.world().resource::<EntityClock>().partial_tick;
        let before = (evaluated(app), partial(app));
        app.update();
        assert_ne!(before.1, partial(app), "the frame moves the partial tick");
        before.0 != evaluated(app)
    }

    #[test]
    fn stopped_frame_animated_entity_evaluates_only_on_change() {
        let mut app = test_app(EntityPack::corpus().unwrap().clone());
        let entity = app
            .world_mut()
            .spawn((living_entity(EntityType::Frog), TickRun::Stopped))
            .id();
        app.update();
        assert!(app.world().get::<FrameAnimated>(entity).is_some());
        let settle = |app: &mut App| [(); 2].map(|()| evaluates_in_next_frame(app, entity));
        assert_eq!(settle(&mut app), [true, false]);

        let mut living = app.world_mut().get_mut::<Living>(entity).unwrap();
        living.walk.speed.current = 0.4;
        assert_eq!(
            [(); 3].map(|()| evaluates_in_next_frame(&mut app, entity)),
            [true, true, false]
        );

        *app.world_mut().get_mut::<TickRun>(entity).unwrap() = TickRun::Ticks;
        assert!(evaluates_in_next_frame(&mut app, entity));
        assert!(evaluates_in_next_frame(&mut app, entity));
    }

    #[test]
    fn a_frog_plays_the_clip_of_its_pose() {
        let cases: [(Pose, &[&str]); 4] = [
            (Pose::Standing, &[]),
            (Pose::Croaking, &["croak"]),
            (Pose::UsingTongue, &["tongue"]),
            (Pose::LongJumping, &["jump"]),
        ];
        let mut app = test_app(EntityPack::corpus().unwrap().clone());
        for (pose, clips) in cases {
            let entity = app
                .world_mut()
                .spawn((living_entity(EntityType::Frog), TickRun::Ticks))
                .insert(pose)
                .id();
            app.update();
            app.update();
            let assets = app.world().resource::<EntityAssets>();
            let slot = app.world().get::<EntitySlot>(entity).unwrap();
            let rig = &assets.pack.entities[usize::from(slot.definition)].rig;
            let animation = &app.world().get::<CpuAnimation>(entity).unwrap().0;
            let mut playing: Vec<&str> = rig
                .animate
                .iter()
                .enumerate()
                .filter(|(entry, _)| animation.summed_weight(rig, *entry) > 0.0)
                .map(|(_, entry)| entry.short_name.as_str())
                .collect();
            playing.sort_unstable();
            assert_eq!(playing, clips, "{pose:?}");
        }
    }

    #[test]
    fn a_stopped_entity_runs_a_chain_of_transitions_and_then_settles() {
        const ANIMATIONS: &str = r#"{"format_version": "1.8.0", "animations": {"animation.chain.a": {
            "loop": true, "bones": {"body": {"rotation": ["q.life_time", 0, 0]}}}}}"#;
        const CONTROLLERS: &str = r#"{"format_version": "1.10.0", "animation_controllers": {
            "controller.animation.chain": {"states": {
                "default": {"animations": ["a"], "transitions": [{"second": "q.all_animations_finished"}]},
                "second": {"transitions": [{"third": "q.all_animations_finished"}]},
                "third": {}}}}}"#;
        let pack = pig_pack(
            r#""animations": {"a": "animation.chain.a", "main": "controller.animation.chain"},
            "scripts": {"animate": ["main"]},"#,
            "Texture.default",
            &[
                ("animations/chain.json", ANIMATIONS),
                ("animation_controllers/chain.json", CONTROLLERS),
            ],
            &PropertyDeclarations::default(),
        );
        let mut app = test_app(pack);
        let entity = app
            .world_mut()
            .spawn((living_entity(EntityType::Pig), TickRun::Stopped))
            .id();
        app.update();
        let evaluations = [(); 4].map(|()| evaluates_in_next_frame(&mut app, entity));
        assert_eq!(evaluations, [true, true, true, false]);
        let animation = &app.world().get::<CpuAnimation>(entity).unwrap().0;
        let rig = &app.world().resource::<EntityAssets>().pack.entities[0].rig;
        let state = animation.controller_state(rig, 0).map(|held| held.state);
        assert_eq!(state, Some(2));
    }

    #[test]
    fn the_layers_follow_the_value_of_the_tick_of_each_property_that_they_read() {
        let mut declarations = PropertyDeclarations::default();
        let [read, unread] = ["test:read", "test:unread"].map(|name| {
            declarations
                .declare(name, PropertyKind::SteppedNumber)
                .unwrap()
        });
        let pack = pig_pack(
            "",
            "q.property('test:read') > 0 ? Texture.default : Texture.default",
            &[],
            &declarations,
        );
        let mut app = test_app(pack);
        let entity = app
            .world_mut()
            .spawn((
                living_entity(EntityType::Pig),
                TickRun::Ticks,
                EntityProperties::default(),
            ))
            .id();
        app.update();
        let slot = app.world().get::<EntitySlot>(entity).unwrap().slot;
        let mut writes_layers = |change: &dyn Fn(&mut EntityWorldMut)| {
            let mut arena = app.world_mut().resource_mut::<SlotArena>();
            let mut state = *arena.state(slot).unwrap();
            let written = state.layer_mask;
            state.layer_mask = 0;
            arena.write_state(slot, state);
            change(&mut app.world_mut().entity_mut(entity));
            app.update();
            let mut arena = app.world_mut().resource_mut::<SlotArena>();
            let mut state = *arena.state(slot).unwrap();
            let wrote = state.layer_mask != 0;
            state.layer_mask = written;
            arena.write_state(slot, state);
            wrote
        };
        let set = |id, value, age| {
            let declarations = &declarations;
            move |entity: &mut EntityWorldMut| {
                entity
                    .get_mut::<EntityProperties>()
                    .unwrap()
                    .set_at_age(declarations, id, Literal::Number(value), age)
                    .unwrap();
            }
        };
        let cases: [(&str, &dyn Fn(&mut EntityWorldMut), bool); 7] = [
            ("an unread property", &set(unread, 1.0, 0), false),
            ("a read property", &set(read, 1.0, 0), true),
            ("the same value", &set(read, 1.0, 0), false),
            ("an unread property again", &set(unread, 2.0, 0), false),
            ("a value for the next tick", &set(read, 5.0, 1), false),
            (
                "the tick of that value",
                &|entity| {
                    entity.insert(Age::new(1));
                },
                true,
            ),
            (
                "a replaced component",
                &|entity| {
                    *entity.get_mut::<EntityProperties>().unwrap() = EntityProperties::default();
                },
                true,
            ),
        ];
        for (name, change, expected) in cases {
            assert_eq!(writes_layers(change), expected, "{name}");
        }
    }

    fn value_packs(expression: &str) -> [EntityPack; 2] {
        let scripts = format!(r#""scripts": {{"scale": "{expression}"}},"#);
        [
            pig_pack(
                &scripts,
                "Texture.default",
                &[],
                &PropertyDeclarations::default(),
            ),
            spinner_pack(expression),
        ]
    }

    #[test]
    fn ceren_vis_002_the_cull_sphere_holds_the_grown_box_of_the_state() {
        let radius = |kind: EntityType, state: Option<KindData>, scale: f64| {
            let pack = EntityPack::corpus().unwrap().clone();
            let mut app = test_app(pack);
            let entity = app
                .world_mut()
                .spawn((living_entity(EntityType::Pig), EntityScale(scale)))
                .id();
            app.update();
            let mut spawned = app.world_mut().entity_mut(entity);
            spawned.insert(kind);
            if let Some(state) = state {
                spawned.insert(state);
            }
            write_everything(&mut app, entity);
            app.update();
            records(&app, entity).0.radius
        };
        let reach = |half_width: f32, height: f32| {
            Vec3::new(half_width + 0.5, height + 0.5, half_width + 0.5).length()
        };
        for (kind, state, scale, reached) in [
            (
                EntityType::Slime,
                Some(KindData::Size(8)),
                1.0,
                reach(2.08, 4.16),
            ),
            (EntityType::Ghast, None, 1.0, reach(2.0, 4.0)),
            (EntityType::Ghast, None, 2.0, reach(4.0, 8.0)),
        ] {
            assert_eq!(
                radius(kind, state, scale),
                f16_up(reached + MOVEMENT_MARGIN),
                "{kind:?} {state:?} {scale}"
            );
        }
    }

    #[test]
    fn a_frame_posed_entity_turns_and_walks_by_the_partial_tick_of_its_run() {
        let mut living = Living {
            previous_body_yaw: 10.0,
            body_yaw: 50.0,
            previous_head_yaw: 20.0,
            head_yaw: 100.0,
            ..Living::default()
        };
        living.walk.advance(1.0, 1.0);
        living.walk.advance(1.0, 1.0);
        let walk = living.walk;
        for run in [TickRun::Ticks, TickRun::Stopped] {
            let mut app = test_app(EntityPack::corpus().unwrap().clone());
            app.world_mut()
                .spawn((living_entity(EntityType::Pig), run, FramePosed))
                .insert(living.clone());
            let mut drawn = None;
            for _ in 0..4 {
                app.update();
                let world = app.world_mut();
                let partial_tick = run.partial_tick(world.resource::<EntityClock>().partial_tick);
                let frame = walk.frame(partial_tick);
                let upload = world.resource_mut::<SlotArena>().take_upload();
                drawn = upload
                    .ticks
                    .last()
                    .map(|entry| {
                        (
                            entry.record.body_yaw,
                            entry.record.head_yaw,
                            entry.record.walk_position,
                            entry.record.walk_speed,
                        )
                    })
                    .or(drawn);
                assert_eq!(
                    drawn,
                    Some((
                        TickRecord::turn_from_degrees(10.0 + 40.0 * partial_tick),
                        TickRecord::turn_from_degrees(20.0 + 80.0 * partial_tick),
                        frame.position.to_bits(),
                        frame.speed.to_bits(),
                    )),
                    "{run:?} {partial_tick}"
                );
            }
        }
    }

    fn records(app: &App, entity: Entity) -> (CullRecord, StateRecord) {
        let slot = app.world().get::<EntitySlot>(entity).unwrap().slot;
        let arena = app.world().resource::<SlotArena>();
        (*arena.cull(slot).unwrap(), *arena.state(slot).unwrap())
    }

    fn settled_upload(app: &mut App) -> SlotUpload {
        for _ in 0..2 {
            app.update();
        }
        app.world_mut().resource_mut::<SlotArena>().take_upload()
    }

    fn write_everything(app: &mut App, entity: Entity) {
        app.world_mut().resource_mut::<EntityAssets>().generation += 1;
        let mut run = app.world_mut().get_mut::<TickRun>(entity).unwrap();
        run.set_changed();
    }

    #[test]
    fn a_value_that_changes_alone_leaves_the_records_of_a_full_rewrite() {
        let upside_down = CustomName(Some(Text::text("Grumm")));
        let look_down = PhysicsTransform::default().with_rotation(Rotation::new(0.0, 30.0));
        let mut walking = Living::default();
        walking.walk.speed.current = 0.4;
        let cases: [(&str, &str, &dyn Fn(&mut EntityWorldMut)); 13] = [
            ("fire", "1 + q.is_on_fire", &|entity| {
                entity.insert(OnFire(true));
            }),
            ("sneaking", "1 + q.is_sneaking", &|entity| {
                entity.insert(ShiftKey(true));
            }),
            ("sprinting", "1 + q.is_sprinting", &|entity| {
                entity.insert(PlayerSprinting(true));
            }),
            ("swimming", "1 + q.is_swimming", &|entity| {
                entity.insert(Swimming(true));
            }),
            ("invisible", "1 + q.is_invisible", &|entity| {
                entity.insert(Invisible(true));
            }),
            ("fall flying", "1 + q.is_fall_flying", &|entity| {
                entity.insert(FallFlying(true));
            }),
            ("using item", "1 + q.is_using_item", &|entity| {
                entity.insert(UsingItem(true));
            }),
            ("spin attacking", "1 + q.is_spin_attacking", &|entity| {
                entity.insert(SpinAttacking(true));
            }),
            ("upside down", "1 + q.target_x_rotation", &|entity| {
                entity.insert(upside_down.clone());
            }),
            ("pose", "1 + q.is_sleeping", &|entity| {
                entity.insert(Pose::Sleeping);
            }),
            ("health", "1 + q.is_alive", &|entity| {
                entity.insert(ShownHealth(0.0));
            }),
            ("baby", "1 + q.is_baby", &|entity| {
                entity.insert(Baby(true));
            }),
            ("scale", "1 + q.model_scale", &|entity| {
                entity.insert(EntityScale(2.0));
            }),
        ];
        for (name, expression, change) in cases {
            for pack in value_packs(expression) {
                let mut app = test_app(pack);
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
                let entity = app
                    .world_mut()
                    .spawn((living_entity(EntityType::Pig), TickRun::Stopped))
                    .insert((
                        look_down,
                        Motion::new(look_down, look_down.translation),
                        walking.clone(),
                    ))
                    .id();
                settled_upload(&mut app);

                change(&mut app.world_mut().entity_mut(entity));
                let changed = settled_upload(&mut app);
                assert_ne!(changed.bytes(), 0, "{name} changes no record");
                let held = records(&app, entity);

                write_everything(&mut app, entity);
                let rewritten = settled_upload(&mut app);
                assert_eq!(records(&app, entity), held, "{name}");
                assert_eq!(rewritten.bytes(), 0, "{name}: {rewritten:?}");
            }
        }
    }

    #[test]
    fn tick_rate_entity_evaluates_only_on_change() {
        let mut app = test_app(spinner_pack("q.life_time * v.speed + q.hurt_time"));
        let entity = app
            .world_mut()
            .spawn((living_entity(EntityType::Pig), TickRun::Ticks))
            .id();
        app.update();
        assert!(!evaluates_in_next_frame(&mut app, entity));

        app.world_mut().get_mut::<Living>(entity).unwrap().hurt_time = 5;
        assert!(evaluates_in_next_frame(&mut app, entity));
        let record = uploaded_inputs(&mut app);
        assert!(
            record.contains(&5.0) && record.contains(&90.0),
            "{record:?}"
        );
        assert!(!evaluates_in_next_frame(&mut app, entity));
    }

    #[test]
    fn a_recorded_clip_holds_its_time_between_ticks() {
        const ELAPSED: f32 = 7.0;
        let mut app = test_app(spinner_pack("q.anim_time * 360 + q.hurt_time"));
        let entity = app
            .world_mut()
            .spawn((
                living_entity(EntityType::Pig),
                TickRun::Ticks,
                RecordedClips(vec![RecordedClip {
                    entry: "spin".into(),
                    elapsed_ticks: ELAPSED,
                }]),
            ))
            .id();
        app.update();
        for _ in 0..3 {
            app.update();
            let world = app.world();
            let clock = world.get::<Age>(entity).unwrap().get() as f32
                + world.resource::<EntityClock>().partial_tick;
            let record = uploaded_inputs(&mut app);
            assert!(
                record
                    .iter()
                    .any(|start| (clock - start - ELAPSED).abs() < 1e-3),
                "{record:?} at {clock}"
            );
        }
    }
}
