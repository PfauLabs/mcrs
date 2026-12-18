use bevy::prelude::*;
use glam::{DVec3, Vec3};
use mcrs_minecraft_client_entity::ItemEntityStack;
use mcrs_minecraft_client_entity_view::{
    CROSSBOW_CHARGE_TICKS, DEFAULT_USE_DURATION_TICKS, LocalPlayerBodyPlugin,
    ThirdPersonItemsPlugin, ViewmodelSyncPlugin, item_use_duration, posed_hand_item_transform,
};
use mcrs_minecraft_client_local_player::SwingTrigger;
use mcrs_minecraft_client_options::ClientOptions;
use mcrs_minecraft_client_player::{LocalPlayerBody, PreviousPosition, player_at};
use mcrs_minecraft_engine_entity::Transform as PhysicsTransform;
use mcrs_minecraft_engine_entity_visual::{CameraMode, host_living_entity};
use mcrs_minecraft_engine_slots::{InSlot, Slots};
use mcrs_minecraft_entity_animation::{
    EntityAnimation, EntityQuery, Pose, PoseBinding, QuerySource,
};
use mcrs_minecraft_entity_library::EntityPack;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_view::EntityViews;
use mcrs_minecraft_entity_visual::{Living, Placement, SyncedData};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_gui_hud::HudVisibility;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_model::item_model_asset::{DisplayContext, RangeProperty};
use mcrs_minecraft_item_model::item_model_context::ItemModelContext;
use mcrs_minecraft_item_model::item_model_eval::Evaluator;
use mcrs_minecraft_item_stack::{Count, ItemStack, Kind, Patch, PatchEntry, UndecodedWireValue};
use mcrs_minecraft_item_table::{ItemTable, StackWithTable};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_render_viewmodel::{HandSide, HeldItemRender, ViewmodelState, WorldHeldItems};
use mcrs_molang::Value;
use mcrs_molang_vm::ScalarVm;

struct SwingInputs {
    attack_time: f32,
    swing_offhand: bool,
}

impl QuerySource for SwingInputs {
    fn query(&self, query: EntityQuery) -> Option<Value> {
        match query {
            EntityQuery::AttackTime => Some(Value::Number(self.attack_time)),
            EntityQuery::SwingOffhand => {
                Some(Value::Number(if self.swing_offhand { 1.0 } else { 0.0 }))
            }
            EntityQuery::IsAlive | EntityQuery::ModelScale => Some(Value::Number(1.0)),
            _ => Some(Value::Number(0.0)),
        }
    }
}

#[test]
fn third_person_held_item_transform_tracks_posed_arm_bone() {
    let pack = EntityPack::repository();
    let player = pack
        .entities
        .iter()
        .find(|entity| entity.rig.identifier == "minecraft:player")
        .unwrap();
    let geometry = player.geometries[0].as_ref().unwrap();
    let binding = PoseBinding::new(&player.rig, geometry);

    let eval_hand = |attack_time: f32, swing_offhand: bool, side: HandSide| {
        let mut animation = EntityAnimation::new(&player.rig);
        let mut vm = ScalarVm::new();
        animation.update(
            &player.rig,
            &mut vm,
            1.0,
            &SwingInputs {
                attack_time,
                swing_offhand,
            },
        );
        let mut pose = Pose::new(&player.rig);
        animation.pose(&player.rig, &mut vm, &binding, &mut pose);
        posed_hand_item_transform(
            geometry,
            &binding,
            &pose,
            side,
            DVec3::new(10.25, 64.0, -3.5),
            0.0,
            1.0,
        )
        .unwrap()
    };

    let (rest_block, rest_right) = eval_hand(0.0, false, HandSide::Right);
    let (swing_block, swing_right) = eval_hand(0.35, false, HandSide::Right);
    assert_eq!(rest_block, [10, 64, -4]);
    assert_eq!(swing_block, rest_block);

    let rest_origin = rest_right.transform_point3(Vec3::ZERO);
    let swing_origin = swing_right.transform_point3(Vec3::ZERO);
    assert!(
        (swing_origin - rest_origin).length() > 0.25,
        "swinging right arm should translate right hand item: rest={rest_origin}, swing={swing_origin}"
    );
    assert!(
        swing_origin.y > rest_origin.y + 0.1,
        "swinging arm should lift hand upward: rest={rest_origin}, swing={swing_origin}"
    );

    let rest_tip = rest_right.transform_vector3(Vec3::Y);
    let swing_tip = swing_right.transform_vector3(Vec3::Y);
    assert!(
        rest_tip.z > 0.9,
        "at yaw 0 (facing +Z), held item +Y should point forward (+Z): rest={rest_tip}"
    );
    let rest_up = rest_right.transform_vector3(Vec3::Z);
    assert!(
        rest_up.y > 0.9,
        "at yaw 0, held item +Z should point upward (+Y), not upside down: rest={rest_up}"
    );
    assert!(
        rest_tip.dot(swing_tip) < 0.7,
        "swinging arm should rotate held item orientation: rest={rest_tip}, swing={swing_tip}"
    );

    let (_, rest_left) = eval_hand(0.0, false, HandSide::Left);
    let (_, swing_left_main) = eval_hand(0.35, false, HandSide::Left);
    assert!(
        (rest_left.transform_point3(Vec3::ZERO) - swing_left_main.transform_point3(Vec3::ZERO))
            .length()
            < 1e-3,
        "left hand should stay still during main-hand swing"
    );

    let (_, swing_left_off) = eval_hand(0.35, true, HandSide::Left);
    assert!(
        (rest_left.transform_point3(Vec3::ZERO) - swing_left_off.transform_point3(Vec3::ZERO))
            .length()
            > 0.25,
        "offhand swing should move left hand item"
    );
}

#[test]
fn viewmodel_sync_gates_visibility_and_drives_swing_and_bobbing() {
    let mut app = App::new();
    app.init_resource::<Time<Fixed>>()
        .init_resource::<CameraMode>()
        .init_resource::<HudVisibility>()
        .init_resource::<ClientOptions>()
        .init_resource::<ViewmodelState>()
        .init_resource::<WorldHeldItems>()
        .add_plugins((LocalPlayerBodyPlugin, ViewmodelSyncPlugin));

    let player = app
        .world_mut()
        .spawn((
            player_at(DVec3::new(0.0, 64.0, 0.0), 0.0, 0.0),
            SyncedData::default(),
            PlayerGameMode(GameMode::Survival),
        ))
        .id();
    let body = app
        .world_mut()
        .spawn((
            host_living_entity(EntityType::Player, Uuid::default(), Placement::default()).unwrap(),
            LocalPlayerBody,
            EntityViews(0),
        ))
        .id();

    app.update();
    let state = app.world().resource::<ViewmodelState>();
    assert!(state.visible);
    assert_eq!(state.main_hand.render, HeldItemRender::BareArm);
    assert_eq!(state.off_hand.render, HeldItemRender::Empty);

    *app.world_mut().resource_mut::<HudVisibility>() = HudVisibility::Hidden;
    app.update();
    assert!(!app.world().resource::<ViewmodelState>().visible);

    *app.world_mut().resource_mut::<HudVisibility>() = HudVisibility::Shown;
    *app.world_mut().resource_mut::<CameraMode>() = CameraMode::ThirdPersonBack;
    app.update();
    assert!(!app.world().resource::<ViewmodelState>().visible);

    *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerGameMode(GameMode::Spectator));
    app.update();
    assert!(!app.world().resource::<ViewmodelState>().visible);

    app.world_mut()
        .entity_mut(player)
        .insert(PlayerGameMode(GameMode::Survival));
    app.world_mut()
        .write_message(SwingTrigger { hand: Hand::Main });
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);
    app.update();

    let state = app.world().resource::<ViewmodelState>();
    assert!(state.visible);
    assert!(
        state.animation.main_swing_progress > 0.0,
        "swing trigger should advance viewmodel swing progress"
    );
    let body_living = app.world().get::<Living>(body).unwrap();
    assert!(
        body_living.swinging,
        "swing trigger should also start third-person swing on LocalPlayerBody"
    );

    for _ in 0..7 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    assert_eq!(
        app.world()
            .resource::<ViewmodelState>()
            .animation
            .main_swing_progress,
        0.0
    );

    let mut pos = DVec3::new(0.0, 64.0, 0.0);
    for _ in 0..10 {
        *app.world_mut().get_mut::<PreviousPosition>(player).unwrap() = PreviousPosition::new(pos);
        pos.x += 0.215;
        app.world_mut()
            .get_mut::<PhysicsTransform>(player)
            .unwrap()
            .translation = pos;
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    let walk_anim = app.world().resource::<ViewmodelState>().animation;
    assert!(
        walk_anim.bob_strength > 0.09 && walk_anim.bob_strength <= 0.1001,
        "walking bob_strength must converge to 0.1, got {}",
        walk_anim.bob_strength
    );
    let walk_dist_after_walk = walk_anim.walk_distance;

    for _ in 0..5 {
        *app.world_mut().get_mut::<PreviousPosition>(player).unwrap() = PreviousPosition::new(pos);
        pos.x += 0.28;
        app.world_mut()
            .get_mut::<PhysicsTransform>(player)
            .unwrap()
            .translation = pos;
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    let sprint_anim = app.world().resource::<ViewmodelState>().animation;
    assert!(
        sprint_anim.bob_strength > 0.09 && sprint_anim.bob_strength <= 0.1001,
        "sprinting bob_strength must stay capped at 0.1, got {}",
        sprint_anim.bob_strength
    );
    assert!(
        sprint_anim.walk_distance - walk_dist_after_walk > 0.8,
        "sprinting must advance walk_distance faster"
    );

    *app.world_mut().get_mut::<PreviousPosition>(player).unwrap() = PreviousPosition::new(pos);
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    let dist_settled = app
        .world()
        .resource::<ViewmodelState>()
        .animation
        .walk_distance;
    for _ in 0..14 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    let stop_anim = app.world().resource::<ViewmodelState>().animation;
    assert!(
        stop_anim.bob_strength < 1e-3,
        "stopping must decay bob_strength to ~0, got {}",
        stop_anim.bob_strength
    );
    assert!(
        (stop_anim.walk_distance - dist_settled).abs() < 1e-5,
        "stopping must freeze walk_distance smoothly"
    );

    *app.world_mut().get_mut::<PreviousPosition>(player).unwrap() = PreviousPosition::new(pos);
    pos.x += 25.0;
    app.world_mut()
        .get_mut::<PhysicsTransform>(player)
        .unwrap()
        .translation = pos;
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    let tp_anim = app.world().resource::<ViewmodelState>().animation;
    assert!(
        tp_anim.bob_strength < 1e-3,
        "teleport must not spike bob_strength, got {}",
        tp_anim.bob_strength
    );
    assert!(
        (tp_anim.walk_distance - dist_settled).abs() < 1e-5,
        "teleport must not jump walk_distance"
    );

    app.world_mut().resource_mut::<ClientOptions>().view_bobbing = false;
    app.update();
    assert!(
        !app.world()
            .resource::<ViewmodelState>()
            .animation
            .view_bobbing
    );
    assert_eq!(
        app.world()
            .resource::<ViewmodelState>()
            .animation
            .bob_strength,
        0.0
    );
}

#[test]
fn crossbow_pull_progresses_across_charge_ticks() {
    let crossbow = Kind(Item::Crossbow.id().number());
    let bow = Kind(Item::Bow.id().number());
    assert_eq!(item_use_duration(crossbow), CROSSBOW_CHARGE_TICKS);
    assert_eq!(item_use_duration(bow), DEFAULT_USE_DURATION_TICKS);

    let table = ItemTable::leak(Vec::new());
    let stack = ItemStack::new(crossbow, Count::ONE);
    let eval_pull = |using: bool, ticks: u32| -> f32 {
        let context = ItemModelContext::new(DisplayContext::FirstpersonRighthand).with_using(
            using,
            ticks,
            item_use_duration(crossbow),
        );
        let evaluator = Evaluator {
            stack: StackWithTable::new(&stack, &table),
            registries: None,
            links: None,
            grass_colormap: None,
            context,
        };
        evaluator.range(&RangeProperty::CrossbowPull)
    };

    assert_eq!(eval_pull(false, 15), 0.0);
    assert_eq!(eval_pull(true, 0), 0.0);
    let mid = eval_pull(true, 12);
    assert!((mid - 12.0 / 25.0).abs() < 1e-4, "mid pull={mid}");
    let past_stage = eval_pull(true, 15);
    assert!(
        past_stage > 0.58 && past_stage < 1.0,
        "tick 15 should exceed stage-1 threshold: {past_stage}"
    );
    assert_eq!(eval_pull(true, 25), 1.0);
    assert_eq!(eval_pull(true, 40), 1.0);
}

#[test]
fn viewmodel_cache_rebuilds_on_same_length_component_patch_edit() {
    let mut app = App::new();
    app.init_resource::<Time<Fixed>>()
        .init_resource::<CameraMode>()
        .init_resource::<HudVisibility>()
        .init_resource::<ClientOptions>()
        .init_resource::<ViewmodelState>()
        .init_resource::<WorldHeldItems>()
        .insert_resource(ItemTable::leak(Vec::new()))
        .add_plugins((LocalPlayerBodyPlugin, ViewmodelSyncPlugin));

    let player = app
        .world_mut()
        .spawn((
            player_at(DVec3::new(0.0, 64.0, 0.0), 0.0, 0.0),
            SyncedData::default(),
            PlayerGameMode(GameMode::Survival),
            Slots::new(41),
        ))
        .id();

    let mut patch_a = Patch::default();
    patch_a.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(3),
        vec![10],
    )));
    assert_eq!(patch_a.len(), 1);

    let stack_entity = app
        .world_mut()
        .spawn((
            Kind(Item::DiamondSword.id().number()),
            Count::ONE,
            patch_a,
            InSlot::new_raw(player, 0),
        ))
        .id();

    app.update();
    let rev_initial = app.world().resource::<ViewmodelState>().revision;

    app.update();
    assert_eq!(
        app.world().resource::<ViewmodelState>().revision,
        rev_initial,
        "steady state with identical patch must not rebuild hand meshes"
    );

    let mut patch_b = Patch::default();
    patch_b.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(3),
        vec![99],
    )));
    assert_eq!(patch_b.len(), 1);
    *app.world_mut().get_mut::<Patch>(stack_entity).unwrap() = patch_b;

    app.update();
    let rev_after_edit = app.world().resource::<ViewmodelState>().revision;
    assert!(
        rev_after_edit > rev_initial,
        "same-length component patch mutation must invalidate hand cache: {rev_initial} -> {rev_after_edit}"
    );

    app.update();
    assert_eq!(
        app.world().resource::<ViewmodelState>().revision,
        rev_after_edit,
        "steady state after patch mutation must stabilize again"
    );
}

#[test]
fn dropped_item_entity_emits_bobbing_rotating_world_vertices() {
    use mcrs_minecraft_entity_visual::{Age, ClientEntity, Motion};
    use mcrs_minecraft_item_model::item_model_bake::bake_all;
    use mcrs_minecraft_item_registries::registry_names::RegistryNames;
    use mcrs_minecraft_item_stack::ItemTemplate;
    use mcrs_minecraft_item_stack_wire::WireStack;
    use mcrs_minecraft_registries::CurrentRegistries;
    use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
    use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
    use mcrs_minecraft_resource_set::resource_set::ResourceSet;
    use mcrs_minecraft_resource_set::vanilla_source::resource_files;

    let pack = ResourceSet::from_files(
        resource_files()
            .iter()
            .map(|(path, bytes)| (path.clone(), bytes.clone())),
    )
    .unwrap();
    let item_models = bake_all(&pack, &mut SpriteRegistry::default()).unwrap();
    let table = test_item_table();
    let registries = test_registries().clone();
    let names = RegistryNames::new(&registries, &table);
    let template = ItemTemplate::new(Kind(Item::Cobblestone.id().number()), Count::ONE);
    let wire = WireStack::write(Some(&template), &names).unwrap();

    let mut app = App::new();
    app.insert_resource(item_models)
        .insert_resource(table)
        .insert_resource(CurrentRegistries::new(registries))
        .add_plugins(ThirdPersonItemsPlugin);

    let item_entity = app
        .world_mut()
        .spawn((
            ClientEntity {
                network_id: 42,
                uuid: Uuid::default(),
                kind: EntityType::Item,
            },
            Motion::new(
                Placement {
                    position: DVec3::new(10.5, 64.0, 8.5),
                    ..Placement::default()
                },
                DVec3::ZERO,
            ),
            Age(0),
            ItemEntityStack(wire),
        ))
        .id();

    app.update();
    let initial = app
        .world()
        .resource::<WorldHeldItems>()
        .item_vertices
        .clone();
    assert!(
        !initial.is_empty(),
        "dropped cobblestone item entity must emit WorldHeldItems vertices"
    );
    assert_eq!(initial[0].block, [10, 64, 8]);

    app.world_mut().get_mut::<Age>(item_entity).unwrap().0 = 15;
    app.update();
    let later = &app.world().resource::<WorldHeldItems>().item_vertices;
    assert_eq!(later.len(), initial.len());
    assert_ne!(
        later, &initial,
        "dropped item vertices must rotate and bob as Age advances"
    );
}

#[test]
fn viewmodel_main_equip_dips_and_raises_over_weapon_attack_cooldown() {
    use mcrs_minecraft_attack_cooldown::AttackCounter;
    use mcrs_minecraft_attribute_key::AttributeBases;
    use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
    use mcrs_minecraft_client_world::GuiTick;
    use mcrs_minecraft_entity_attribute::{AttributeInstances, InstanceEdit};

    let mut app = App::new();
    app.init_resource::<Time<Fixed>>()
        .init_resource::<CameraMode>()
        .init_resource::<HudVisibility>()
        .init_resource::<ClientOptions>()
        .init_resource::<ViewmodelState>()
        .init_resource::<WorldHeldItems>()
        .insert_resource(GuiTick(100))
        .add_plugins((LocalPlayerBodyPlugin, ViewmodelSyncPlugin));

    let bases = AttributeBases::new(&[Attribute::AttackSpeed], &[]);
    let mut attrs = AttributeInstances::new(bases);
    let _ = attrs.apply(Attribute::AttackSpeed, &InstanceEdit::SetBase(1.0));

    let player = app
        .world_mut()
        .spawn((
            player_at(DVec3::new(0.0, 64.0, 0.0), 0.0, 0.0),
            SyncedData::default(),
            PlayerGameMode(GameMode::Survival),
            AttackCounter { reset_at: 0 },
            attrs,
        ))
        .id();

    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert!(
        (app.world()
            .resource::<ViewmodelState>()
            .animation
            .main_equip_progress
            - 1.0)
            .abs()
            < 1e-4,
        "fully charged weapon starts raised at 1.0"
    );

    app.world_mut()
        .get_mut::<AttackCounter>(player)
        .unwrap()
        .reset_at = 100;
    for step in 1..=4 {
        app.world_mut().resource_mut::<GuiTick>().0 = 100 + step;
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    let dipped = app
        .world()
        .resource::<ViewmodelState>()
        .animation
        .main_equip_progress;
    assert!(
        dipped < 0.05,
        "axe must dip near bottom right after swing, got {dipped}"
    );

    for step in 5..=10 {
        app.world_mut().resource_mut::<GuiTick>().0 = 100 + step;
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    let mid = app
        .world()
        .resource::<ViewmodelState>()
        .animation
        .main_equip_progress;
    assert!(
        mid > dipped && (mid - 0.125).abs() < 1e-4,
        "axe should follow cubic charge curve at tick 10 (0.5^3 = 0.125), got {mid}"
    );

    for step in 11..=21 {
        app.world_mut().resource_mut::<GuiTick>().0 = 100 + step;
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    let charged = app
        .world()
        .resource::<ViewmodelState>()
        .animation
        .main_equip_progress;
    assert!(
        (charged - 1.0).abs() < 1e-4,
        "axe must reach full height 1.0 after 20 ticks, got {charged}"
    );
}
