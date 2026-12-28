use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use glam::DVec3;
use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::InitialHealth;
use mcrs_minecraft_engine_damage::spawn_health;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_mob::AttackTarget;
use mcrs_minecraft_engine_mob::AttackTargetChange;
use mcrs_minecraft_engine_mob::AttackTargetRequest;
use mcrs_minecraft_engine_mob::ExpectedTarget;
use mcrs_minecraft_engine_mob::TargetCause;
use mcrs_minecraft_engine_mob_ai::MindCommandsExt;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_physics_fixtures::use_threads;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_goals::GoalKey;
use mcrs_minecraft_mob_ai::Anger;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_mob_effect::Effect;
use mcrs_minecraft_mob_effect::EffectDuration;
use mcrs_minecraft_mob_effect::EffectFlags;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_vanilla_mob_ai::ANGRY_PLAYER_TARGET;
use mcrs_minecraft_vanilla_mob_ai::HURT_BY_TARGET;
use mcrs_minecraft_vanilla_mob_ai::PREY_TARGET;
use mcrs_minecraft_vanilla_mob_ai::RESET_UNIVERSAL_ANGER;
use mcrs_minecraft_vanilla_mob_ai::SKELETON_TARGET;
use mcrs_minecraft_vanilla_mob_ai::WolfGoals;

const ATTACKER: u128 = 100;
const PREY: u128 = 101;
const HOLDER: u128 = 102;
const DAMAGE: Id<DamageType> = Id::checked(7, 8).expect("an id");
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
    DiesFarAway,
    Removed,
    TurnsCreative,
}

type Change = (Option<EntityUuid>, Option<EntityUuid>, TargetCause, bool);

#[derive(Resource, Default)]
struct Changes(Vec<Change>);

struct Case {
    hunting: bool,
    refused: Option<EntityUuid>,
    changes: Vec<Change>,
    held: [Option<EntityUuid>; 2],
}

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
            Attacker::Player => scene.spawn_player(ATTACKER, attacker_at),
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

    fn set_difficulty(&mut self, difficulty: Difficulty) {
        self.scene
            .app
            .world_mut()
            .insert_resource(WorldDifficulty::new(difficulty));
    }

    fn strike_first_wolf(&mut self) {
        let mut source = DamageSource::of(DAMAGE);
        source.cause.causing = Some(EntityUuid::from_u128(ATTACKER));
        self.scene
            .hit(self.wolves[0], Hit::new(1.0, source))
            .expect("a wolf has a key and a body");
    }

    fn target(&self, mob: Entity) -> Option<EntityUuid> {
        self.scene
            .app
            .world()
            .get::<AttackTarget>(mob)
            .and_then(|target| target.get())
    }

    fn targets(&self) -> Vec<Option<EntityUuid>> {
        self.wolves.iter().map(|&wolf| self.target(wolf)).collect()
    }

    fn anger_target(&self) -> Option<EntityUuid> {
        self.scene
            .app
            .world()
            .get::<Anger>(self.wolves[0])
            .and_then(|anger| anger.target)
    }

    fn farm_animal_that_a_plugin_sets_on_the_attacker(&mut self) -> Entity {
        let at = DVec3::new(4.5, f64::from(FLOOR), 8.5);
        let holder = spawn_mob(&mut self.scene, HOLDER, EntityType::Pig, at);
        let world = self.scene.app.world_mut();
        world.commands().queue(AttackTargetRequest {
            mob: holder,
            target: Some(EntityUuid::from_u128(ATTACKER)),
            expected: ExpectedTarget::Any,
            cause: TargetCause::Plugin,
        });
        world.flush();
        holder
    }

    fn kill_the_player(&mut self) {
        let world = self.scene.app.world_mut();
        spawn_health(
            world.commands().entity(self.attacker),
            InitialHealth::new(0.0),
        );
        world.flush();
    }
}

fn spawn_mob(scene: &mut TestScene, key: u128, kind: EntityType, at: DVec3) -> Entity {
    scene
        .request_mob(key, kind, at)
        .expect("the server spawns a mob of this type")
}

#[test]
fn a_struck_wolf_and_the_wolves_near_it_target_the_attacker_until_it_is_gone() {
    let cases = [
        (Attacker::Pig, Fate::Stays, true, true),
        (Attacker::Pig, Fate::Dies, false, false),
        (Attacker::Pig, Fate::Removed, false, true),
        (Attacker::Player, Fate::Stays, true, true),
        (Attacker::Player, Fate::Dies, false, false),
        (Attacker::Player, Fate::DiesFarAway, false, true),
        (Attacker::Player, Fate::Removed, false, true),
        (Attacker::Player, Fate::TurnsCreative, false, false),
    ];
    for (attacker, fate, kept, angry) in cases {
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
        let holder = scene.farm_animal_that_a_plugin_sets_on_the_attacker();
        scene.run();
        assert_eq!(scene.target(holder), target, "{attacker:?} holder");
        match (attacker, fate) {
            (_, Fate::Stays) => {}
            (Attacker::Pig, Fate::Dies | Fate::DiesFarAway) => {
                let hit = Hit::new(1000.0, DamageSource::of(DAMAGE));
                scene
                    .scene
                    .hit(scene.attacker, hit)
                    .expect("a pig has a key and a body");
            }
            (Attacker::Player, Fate::Dies) => scene.kill_the_player(),
            (Attacker::Player, Fate::DiesFarAway) => {
                scene
                    .scene
                    .app
                    .world_mut()
                    .get_mut::<Transform>(scene.attacker)
                    .expect("a player has a transform")
                    .translation
                    .x = -60.0;
                scene.run();
                scene.kill_the_player();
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
        assert_eq!(
            targets[1],
            held(target),
            "the near wolf, {attacker:?} {fate:?}"
        );
        assert_eq!(
            scene.target(holder),
            held(target),
            "the farm animal, {attacker:?} {fate:?}"
        );
        assert_eq!(
            scene.anger_target(),
            target.filter(|_| angry),
            "the anger, {attacker:?} {fate:?}"
        );
    }
}

#[test]
fn peaceful_forgives_a_player_for_good_and_no_other_mob() {
    let cases = [
        (Attacker::Pig, Difficulty::Peaceful, true),
        (Attacker::Player, Difficulty::Normal, false),
    ];
    for (attacker, at_the_hit, kept) in cases {
        let mut scene = Scene::new(attacker);
        scene.set_difficulty(at_the_hit);
        scene.run();
        scene.strike_first_wolf();
        scene.run();
        let target = Some(EntityUuid::from_u128(ATTACKER));
        assert_eq!(scene.targets()[0], target, "{attacker:?} after the hit");
        scene.set_difficulty(Difficulty::Peaceful);
        scene.run();
        let held = target.filter(|_| kept);
        assert_eq!(scene.targets()[0], held, "{attacker:?} in peaceful");
        scene.set_difficulty(Difficulty::Normal);
        scene.run();
        assert_eq!(scene.targets()[0], held, "{attacker:?} after peaceful");
    }
}

#[test]
fn a_wolf_takes_no_prey_that_it_does_not_see_or_without_its_target_goals() {
    let prey = Some(EntityUuid::from_u128(PREY));
    let target_goals: &[GoalKey] = &[
        HURT_BY_TARGET,
        ANGRY_PLAYER_TARGET,
        PREY_TARGET,
        SKELETON_TARGET,
        RESET_UNIVERSAL_ANGER,
    ];
    for (invisible, removed, expected) in [
        (false, &[][..], prey),
        (true, &[], None),
        (false, target_goals, None),
    ] {
        let mut scene = Scene::new(Attacker::Pig);
        let at = DVec3::new(0.5, f64::from(FLOOR), 4.5);
        let sheep = spawn_mob(&mut scene.scene, PREY, EntityType::Sheep, at);
        if invisible {
            let effect = Effect::new(
                MobEffect::Invisibility,
                0,
                EffectDuration::Infinite,
                EffectFlags::default(),
            );
            let mut effects = ActiveEffects::default();
            let _ = effects.add(effect, |_| true, &mut Vec::new());
            scene
                .scene
                .app
                .world_mut()
                .entity_mut(sheep)
                .insert(effects);
        }
        let world = scene.scene.app.world_mut();
        for &goal in removed {
            world.commands().entity(scene.wolves[0]).remove_goal(goal);
        }
        world.flush();
        scene.run();
        scene.run();
        assert_eq!(
            scene.targets()[0],
            expected,
            "invisible {invisible}, without {} goals",
            removed.len()
        );
    }
}

#[test]
fn a_refused_target_reaches_no_other_wolf_and_keeps_the_older_target() {
    let attacker = Some(EntityUuid::from_u128(ATTACKER));
    let prey = Some(EntityUuid::from_u128(PREY));
    let cases = [
        Case {
            hunting: false,
            refused: None,
            changes: vec![(None, attacker, TargetCause::HurtBy, false)],
            held: [attacker, attacker],
        },
        Case {
            hunting: false,
            refused: attacker,
            changes: vec![(None, attacker, TargetCause::HurtBy, true)],
            held: [None, None],
        },
        Case {
            hunting: true,
            refused: None,
            changes: vec![
                (None, prey, TargetCause::Nearest, false),
                (prey, attacker, TargetCause::HurtBy, false),
            ],
            held: [attacker, prey],
        },
        Case {
            hunting: true,
            refused: attacker,
            changes: vec![
                (None, prey, TargetCause::Nearest, false),
                (prey, attacker, TargetCause::HurtBy, true),
            ],
            held: [prey, prey],
        },
        Case {
            hunting: true,
            refused: prey,
            changes: vec![
                (None, prey, TargetCause::Nearest, true),
                (None, prey, TargetCause::Nearest, false),
                (prey, attacker, TargetCause::HurtBy, false),
            ],
            held: [attacker, prey],
        },
    ];
    for Case {
        hunting,
        refused,
        changes: expected,
        held,
    } in cases
    {
        let mut scene = Scene::new(Attacker::Pig);
        if hunting {
            let at = DVec3::new(0.5, f64::from(FLOOR), 4.5);
            spawn_mob(&mut scene.scene, PREY, EntityType::Sheep, at);
        }
        let struck = scene.wolves[0];
        scene.scene.app.init_resource::<Changes>().add_observer(
            move |mut change: On<AttackTargetChange>, mut changes: ResMut<Changes>| {
                if change.event_target() != struck {
                    return;
                }
                let first = changes.0.iter().all(|&(.., cancelled)| !cancelled);
                if first && refused.is_some() && change.to == refused {
                    change.event_mut().cancelled = true;
                }
                changes
                    .0
                    .push((change.from, change.to, change.cause, change.cancelled));
            },
        );
        scene.run();
        scene.run();
        scene.strike_first_wolf();
        scene.run();
        let changes = &scene.scene.app.world().resource::<Changes>().0;
        assert_eq!(
            changes.as_slice(),
            expected.as_slice(),
            "hunting {hunting} refused {refused:?}"
        );
        assert_eq!(
            scene.targets().get(..2),
            Some(held.as_slice()),
            "hunting {hunting} refused {refused:?}"
        );
    }
}

#[test]
fn a_redirected_target_stays_and_feeds_the_anger() {
    let attacker = Some(EntityUuid::from_u128(ATTACKER));
    let other = Some(EntityUuid::from_u128(HOLDER));
    let mut scene = Scene::new(Attacker::Pig);
    let at = DVec3::new(0.5, f64::from(FLOOR), 8.5);
    spawn_mob(&mut scene.scene, HOLDER, EntityType::Pig, at);
    scene
        .scene
        .app
        .add_observer(move |mut change: On<AttackTargetChange>| {
            if change.to == attacker {
                change.event_mut().to = other;
            }
        });
    scene.run();
    scene.strike_first_wolf();
    for run in 0..2 {
        scene.run();
        assert_eq!(scene.targets()[..2], [other, None], "run {run}");
        assert_eq!(scene.anger_target(), other, "run {run}");
    }
}
