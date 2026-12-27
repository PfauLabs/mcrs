use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_damage::type_max_health;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::AttackTargetChange;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_attributes::spawn_attributes;
use mcrs_minecraft_engine_physics::mob_body;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_vanilla_mob_ai::WolfGoals;

const ATTACKER: u128 = 100;
const PREY: u128 = 101;
const DAMAGE: u32 = 7;
const SETTLE: u64 = 12;

#[derive(Clone, Copy, Debug)]
enum Attacker {
    Pig,
    Player,
}

#[derive(Clone, Copy, Debug)]
enum Fate {
    Stays,
    Dies,
    Removed,
    TurnsCreative,
}

type Change = (Option<EntityUuid>, Option<EntityUuid>, bool);

#[derive(Resource, Default)]
struct Changes(Vec<Change>);

fn wolf_ai(entity_type: EntityType) -> Option<WolfGoals> {
    (entity_type == EntityType::Wolf).then(WolfGoals::default)
}

struct Scene {
    scene: TestScene,
    time: i64,
    wolves: Vec<Entity>,
    attacker: Entity,
}

impl Scene {
    fn new(attacker: Attacker) -> Self {
        use_threads(8);
        let mut scene = TestScene::new(2, 0, 0, 1);
        scene
            .app
            .add_plugins(MobAiPlugin::new(wolf_ai, PANIC_CAUSES));
        let attacker_at = DVec3::new(4.5, f64::from(FLOOR), 4.5);
        let attacker = match attacker {
            Attacker::Pig => spawn_mob(&mut scene, ATTACKER, EntityType::Pig, attacker_at),
            Attacker::Player => scene
                .app
                .world_mut()
                .spawn((
                    Player,
                    Owner(PlayerSession(1)),
                    EntityUuid::from_u128(ATTACKER),
                    Transform {
                        translation: attacker_at,
                        ..Transform::IDENTITY
                    },
                    Pose::Standing,
                ))
                .id(),
        };
        let wolves = [0.5, 8.5, 40.5]
            .into_iter()
            .zip(1..)
            .map(|(x, key)| {
                let at = DVec3::new(x, f64::from(FLOOR), 0.5);
                spawn_mob(&mut scene, key, EntityType::Wolf, at)
            })
            .collect();
        Self {
            scene,
            time: 1,
            wolves,
            attacker,
        }
    }

    fn run(&mut self) {
        for _ in 0..SETTLE {
            self.scene
                .app
                .world_mut()
                .insert_resource(GameTime(self.time));
            self.scene.step();
            self.time += 1;
        }
    }

    fn strike_first_wolf(&mut self) {
        let mut source = DamageSource::of(DAMAGE);
        source.cause.causing = Some(EntityUuid::from_u128(ATTACKER));
        self.scene
            .hit(self.wolves[0], Hit::new(1.0, source))
            .expect("a wolf has a key and a body");
    }

    fn targets(&self) -> Vec<Option<EntityUuid>> {
        self.wolves
            .iter()
            .map(|&wolf| {
                self.scene
                    .app
                    .world()
                    .get::<AttackTarget>(wolf)
                    .and_then(|target| target.get())
            })
            .collect()
    }
}

fn spawn_mob(scene: &mut TestScene, key: u128, kind: EntityType, at: DVec3) -> Entity {
    let world = scene.app.world_mut();
    let id = EntityId(u32::try_from(key).unwrap());
    let entity = world.spawn((Age::new(0), MotionId(id))).id();
    spawn_server_body(
        world.commands().entity(entity),
        EntityUuid::from_u128(key),
        kind,
        mob_body(at),
    );
    world.commands().entity(entity).insert(Mob {
        looks: MobLooks::default(),
        tags: Vec::new(),
    });
    let bases = attribute_bases(kind).expect("a living type has attribute bases");
    spawn_attributes(
        world.commands().entity(entity),
        AttributeInstances::new(bases),
    );
    spawn_health(
        world.commands().entity(entity),
        InitialHealth::new(type_max_health(kind)),
    );
    world.flush();
    entity
}

#[test]
fn a_struck_wolf_and_the_wolves_near_it_target_the_attacker_until_it_is_gone() {
    let cases = [
        (Attacker::Pig, Fate::Stays, true),
        (Attacker::Pig, Fate::Dies, false),
        (Attacker::Pig, Fate::Removed, false),
        (Attacker::Player, Fate::Stays, true),
        (Attacker::Player, Fate::Dies, false),
        (Attacker::Player, Fate::Removed, false),
        (Attacker::Player, Fate::TurnsCreative, false),
    ];
    for (attacker, fate, kept) in cases {
        let mut scene = Scene::new(attacker);
        scene.run();
        assert_eq!(scene.targets(), [None; 3], "{attacker:?} before the hit");
        scene.strike_first_wolf();
        scene.run();
        let target = Some(EntityUuid::from_u128(ATTACKER));
        assert_eq!(
            scene.targets(),
            [target, target, None],
            "{attacker:?} after the hit"
        );
        match (attacker, fate) {
            (_, Fate::Stays) => {}
            (Attacker::Pig, Fate::Dies) => {
                let hit = Hit::new(1000.0, DamageSource::of(DAMAGE));
                scene
                    .scene
                    .hit(scene.attacker, hit)
                    .expect("a pig has a key and a body");
            }
            (Attacker::Player, Fate::Dies) => {
                let world = scene.scene.app.world_mut();
                spawn_health(
                    world.commands().entity(scene.attacker),
                    InitialHealth::new(0.0),
                );
                world.flush();
            }
            (_, Fate::Removed) => {
                scene.scene.app.world_mut().despawn(scene.attacker);
            }
            (_, Fate::TurnsCreative) => {
                scene
                    .scene
                    .app
                    .world_mut()
                    .entity_mut(scene.attacker)
                    .insert(PlayerGameMode(GameMode::Creative));
            }
        }
        scene.run();
        let held = |target: Option<EntityUuid>| target.filter(|_| kept);
        let targets = scene.targets();
        assert_eq!(targets[0], held(target), "{attacker:?} {fate:?}");
        if !matches!(fate, Fate::Removed) {
            assert_eq!(
                targets[1],
                held(target),
                "the near wolf, {attacker:?} {fate:?}"
            );
        }
    }
}

#[test]
fn a_refused_target_reaches_no_other_wolf_and_leaves_no_older_target() {
    let attacker = Some(EntityUuid::from_u128(ATTACKER));
    let prey = Some(EntityUuid::from_u128(PREY));
    let cases = [
        (false, false, vec![(None, attacker, false)], attacker),
        (false, true, vec![(None, attacker, true)], None),
        (
            true,
            false,
            vec![
                (None, prey, false),
                (prey, None, false),
                (None, attacker, false),
            ],
            prey,
        ),
        (
            true,
            true,
            vec![
                (None, prey, false),
                (prey, None, false),
                (None, attacker, true),
            ],
            prey,
        ),
    ];
    for (hunting, refused, expected, neighbour) in cases {
        let mut scene = Scene::new(Attacker::Pig);
        if hunting {
            let at = DVec3::new(0.5, f64::from(FLOOR), 4.5);
            spawn_mob(&mut scene.scene, PREY, EntityType::Sheep, at);
        }
        let struck = scene.wolves[0];
        scene.scene.app.init_resource::<Changes>().add_observer(
            move |mut change: On<AttackTargetChange>, mut changes: ResMut<Changes>| {
                if change.mob != struck {
                    return;
                }
                if refused && change.to == Some(EntityUuid::from_u128(ATTACKER)) {
                    change.event_mut().cancelled = true;
                }
                changes.0.push((change.from, change.to, change.cancelled));
            },
        );
        scene.run();
        scene.run();
        scene.strike_first_wolf();
        scene.run();
        let changes = &scene.scene.app.world().resource::<Changes>().0;
        let asked = changes.iter().filter(|change| change.1 == attacker).count();
        assert_eq!(asked, 1, "hunting {hunting} refused {refused}");
        assert_eq!(
            changes.get(..expected.len()),
            Some(expected.as_slice()),
            "hunting {hunting} refused {refused}"
        );
        assert_eq!(
            scene.targets()[1],
            neighbour,
            "hunting {hunting} refused {refused}"
        );
    }
}
