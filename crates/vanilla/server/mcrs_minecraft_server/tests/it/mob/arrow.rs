use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::DVec3;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_damage::{DamageTags, DamageTypeRules};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_damage::damage_type_id;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, InDimension};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion::{Body, Orientation};
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite};
use mcrs_minecraft_engine_host::BirthClockPlugin;
use mcrs_minecraft_engine_projectile::{
    Launch, LaunchedBy, Projectile, ProjectileHitCheck, ProjectileHitClaim, ProjectilePlugin,
    Struck, projectile_body,
};
use mcrs_minecraft_entity_data_key::damage_type_keys::ARROW;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::Arrow;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_projectile::Flight;
use mcrs_minecraft_protocol::Bounded;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityMotion;
use mcrs_minecraft_protocol_clientbound::game_event::GameEventKind;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChatCommand, ServerboundPlayerLoaded,
};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_server::{
    VanillaArrowPlugin, VanillaBlocksPlugin, VanillaEntityAttributesPlugin,
    VanillaEntityPhysicsPlugin,
};
use mcrs_minecraft_vanilla_arrow::InGround;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::command::commands::load_stone_column;
use crate::host_app::{self, PlayServer, own_decoded, sent_to};
use crate::mob::mob_replication::mob_entities;
use crate::support::write_block;

const ALICE: Uuid = Uuid::from_u128(111);
const BOB: Uuid = Uuid::from_u128(222);
const FORWARD: DVec3 = DVec3::new(0.0, 0.0, 3.0);
const START: DVec3 = DVec3::new(8.5, 64.5, 10.0);
const TARGET: DVec3 = DVec3::new(8.5, 64.0, 12.0);

#[derive(Resource)]
struct Claims;

fn claim(mut claim: On<ProjectileHitClaim>, claims: Option<Res<Claims>>) {
    if claims.is_some() {
        let _ = claim.event_mut().claim();
    }
}

fn claims_plugin(app: &mut App) {
    app.add_observer(claim);
}

struct Field {
    server: PlayServer,
    alice: Entity,
    bob: Entity,
    archer: Entity,
}

impl Field {
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(plugins: fn(&mut App)) -> Self {
        let mut app = host_app::make_host_app();
        app.add_dimension_plugin(plugins);
        app.add_plugins(BirthClockPlugin);
        app.add_plugins(CommandPlugin::<VanillaCommands>::new());
        app.add_plugins((
            VanillaCommandsPlugin,
            VanillaBlocksPlugin::default(),
            VanillaEntityPhysicsPlugin,
            VanillaEntityAttributesPlugin,
            VanillaArrowPlugin,
            ProjectilePlugin,
        ));
        app.add_dimension_plugin(claims_plugin);
        let mut server = PlayServer::start(app, &[(ALICE, 2)], 0);
        load_stone_column(&mut server);
        let (alice, _) = server.join(ALICE, "Alice");
        let (bob, _) = server.join(BOB, "Bob");
        server.queue(alice, &ServerboundPlayerLoaded);
        server.queue(bob, &ServerboundPlayerLoaded);
        let _ = server.ticks_all(2);
        let archer = server.player(alice);
        Self {
            server,
            alice,
            bob,
            archer,
        }
    }

    fn pig(&mut self) -> Entity {
        let command = format!(
            "summon minecraft:pig {} {} {} {{NoAI:1b,OnGround:1b}}",
            TARGET.x, TARGET.y, TARGET.z
        );
        self.server.queue(
            self.alice,
            &ServerboundChatCommand {
                command: Bounded(&command),
            },
        );
        let _ = self.server.ticks_all(3);
        mob_entities(&mut self.server).pop().unwrap().entity
    }

    fn bob_at_target(&mut self, mode: GameMode) -> Entity {
        let bob = self.server.player(self.bob);
        self.server.set_game_mode(bob, mode);
        self.server
            .world()
            .get_mut::<Transform>(bob)
            .unwrap()
            .translation = TARGET;
        let _ = self.server.ticks_all(1);
        bob
    }

    fn shoot(&mut self, position: DVec3, velocity: DVec3) -> Entity {
        self.launch(Launch::new(Flight::ARROW, position, velocity))
    }

    fn launch(&mut self, launch: Launch) -> Entity {
        let body = projectile_body(EntityUuid::from_u128(5), launch).unwrap();
        let world = self.server.world();
        world.spawn((Arrow, body, LaunchedBy(self.archer))).id()
    }

    fn arrow_in_the_ground(&mut self) -> Entity {
        let above = DVec3::new(8.5, 66.0, 10.0);
        let arrow = self.shoot(above, DVec3::NEG_Y * 3.0);
        let _ = self.server.ticks_all(3);
        assert_eq!(self.in_ground(arrow), Some(InGround(true)));
        arrow
    }

    fn in_ground(&mut self, arrow: Entity) -> Option<InGround> {
        self.server.world().get::<InGround>(arrow).copied()
    }

    fn resume(&mut self, arrow: Entity, velocity: DVec3) -> Mut<'_, Projectile> {
        let world = self.server.world();
        let mut projectile = world.get_mut::<Projectile>(arrow).unwrap();
        projectile.resume(velocity);
        projectile
    }

    fn position(&mut self, entity: Entity) -> DVec3 {
        let world = self.server.world();
        world.get::<Body>(entity).unwrap().state().position
    }

    fn position_of_player(&mut self, player: Entity) -> DVec3 {
        let world = self.server.world();
        world.get::<Transform>(player).unwrap().translation
    }

    fn velocity(&mut self, entity: Entity) -> DVec3 {
        let world = self.server.world();
        world.get::<Body>(entity).unwrap().state().velocity
    }

    fn health(&mut self, entity: Entity) -> f32 {
        host_app::health_view(self.server.world(), entity)
            .unwrap()
            .health
            .health
    }

    fn hears_the_hit(&self, packets: Vec<OutboundPlayerPacket>) -> bool {
        let session = self.server.session_of(self.alice).unwrap();
        sent_to(session, packets).iter().any(|packet| {
            matches!(packet, PacketPayload::GameEvent(event)
                if matches!(event.game_event, GameEventKind::PlayArrowHitSound))
        })
    }
}

#[test]
fn prj_ent_002_an_arrow_hurts_a_mob_by_its_speed_and_pushes_it() {
    let mut field = Field::new();
    let pig = field.pig();
    let before = field.health(pig);
    let arrow = field.shoot(START, FORWARD);
    let packets = field.server.ticks_all(3);
    assert_eq!(before - field.health(pig), 6.0);
    assert!(!field.hears_the_hit(packets), "the target is not a player");
    let world = field.server.world();
    assert!(
        world.get_entity(arrow).is_err(),
        "the hit removes the arrow"
    );
    let push = field.velocity(pig);
    assert!(
        push.z > 0.1 && push.x.abs() < 1.0E-3,
        "the push is along the flight: {push}"
    );
}

#[test]
fn prj_ent_007_a_damage_type_without_knockback_does_not_push_the_target() {
    let mut field = Field::new();
    let pig = field.pig();
    let before = field.health(pig);
    let world = field.server.world();
    let arrow = damage_type_id(world.resource::<CurrentRegistries>(), ARROW).unwrap();
    let tags = (0..=arrow).map(|id| {
        if id == arrow {
            DamageTags::NO_KNOCKBACK
        } else {
            DamageTags::default()
        }
    });
    world.insert_resource(DamageTypeRules::new(tags));
    field.shoot(START, FORWARD);
    let _ = field.server.ticks_all(3);
    assert_eq!(before - field.health(pig), 6.0);
    assert_eq!(field.velocity(pig), DVec3::ZERO);
}

#[test]
fn prj_lib_002_a_claimed_hit_does_no_vanilla_damage() {
    let mut field = Field::new();
    let world = field.server.world();
    world.insert_resource(Claims);
    let pig = field.pig();
    let before = field.health(pig);
    let arrow = field.shoot(START, FORWARD);
    let _ = field.server.ticks_all(3);
    assert_eq!(field.health(pig), before);
    let world = field.server.world();
    assert!(world.get::<Projectile>(arrow).unwrap().is_stopped());
}

#[test]
fn prj_ent_004_a_hit_on_a_player_pushes_it_and_tells_the_owner() {
    let mut field = Field::new();
    let bob = field.bob_at_target(GameMode::Survival);
    let before = field.health(bob);
    field.shoot(START, FORWARD);
    let packets = field.server.ticks_all(3);
    assert_eq!(before - field.health(bob), 6.0);
    assert!(field.hears_the_hit(packets.clone()));
    let session = field.server.session_of(field.bob).unwrap();
    let own = sent_to(session, packets);
    let pushes = own_decoded::<ClientboundSetEntityMotion>(&own).count();
    assert_eq!(pushes, 1);
}

#[test]
fn prj_lib_004_the_last_flight_pushes_the_target_and_tells_the_owner() {
    let mut field = Field::new();
    let bob = field.bob_at_target(GameMode::Survival);
    let before = field.health(bob);
    let arrow = field.launch(Launch {
        lifetime: 1,
        ..Launch::new(Flight::ARROW, START, FORWARD)
    });
    let packets = field.server.ticks_all(3);
    assert!(field.server.world().get_entity(arrow).is_err());
    assert_eq!(before - field.health(bob), 6.0);
    assert!(field.hears_the_hit(packets.clone()));
    let session = field.server.session_of(field.bob).unwrap();
    let own = sent_to(session, packets);
    let pushes = own_decoded::<ClientboundSetEntityMotion>(&own).count();
    assert_eq!(pushes, 1);
}

#[test]
fn prj_ent_005_an_arrow_bounces_off_a_target_that_rejects_the_hit() {
    let mut field = Field::new();
    let bob = field.bob_at_target(GameMode::Creative);
    let before = field.health(bob);
    let arrow = field.shoot(START, FORWARD);
    let packets = field.server.ticks_all(1);
    assert!(!field.hears_the_hit(packets));
    assert_eq!(field.health(bob), before);
    let world = field.server.world();
    let turned = world.get::<Orientation>(arrow).unwrap().state().yaw;
    assert!((170.0..=190.0).contains(&turned), "{turned}");
    let hit = field.position(arrow);
    let _ = field.server.ticks_all(1);
    let forces = |velocity: DVec3| {
        velocity * f64::from(Flight::ARROW.air_drag) - DVec3::Y * Flight::ARROW.gravity
    };
    let bounced = forces(FORWARD * -0.1);
    let moved = field.position(arrow) - hit;
    assert!(moved.abs_diff_eq(bounced, 1.0E-9), "{moved}");
    let velocity = field.velocity(arrow);
    assert!(velocity.abs_diff_eq(forces(bounced), 1.0E-9), "{velocity}");
    let _ = field.server.ticks_all(3);
    let position = field.position(arrow);
    assert!(
        position.z < TARGET.z - 0.4,
        "the arrow flies back: {position}"
    );
}

#[test]
fn prj_blk_001_and_002_an_arrow_sticks_in_a_block_until_the_block_changes() {
    let mut field = Field::new();
    let above = DVec3::new(8.5, 66.0, 12.5);
    let arrow = field.shoot(above, DVec3::NEG_Y * 3.0);
    let _ = field.server.ticks_all(5);
    let ground = |field: &mut Field| {
        let world = field.server.world();
        let position = world.get::<Body>(arrow).unwrap().state().position;
        (*world.get::<InGround>(arrow).unwrap(), position.y)
    };
    let (in_ground, height) = ground(&mut field);
    assert_eq!(in_ground, InGround(true));
    assert!((height - 64.05).abs() < 1.0E-6, "{height}");
    let dimension = field
        .server
        .world()
        .get::<InDimension>(field.archer)
        .unwrap()
        .0;
    write_block(
        &mut field.server,
        dimension,
        BlockPos::new(8, 63, 12),
        BlockStateId::AIR,
        BlockUpdateFlags::all(),
    );
    let mut heights = Vec::new();
    while ground(&mut field).0 == InGround(true) && heights.len() < 5 {
        let _ = field.server.ticks_all(1);
        heights.push(field.velocity(arrow).y);
    }
    assert_eq!(
        heights.last(),
        Some(&0.0),
        "no flight in the tick of the release"
    );
    let _ = field.server.ticks_all(1);
    assert_eq!(field.velocity(arrow).y, -Flight::ARROW.gravity);
    let _ = field.server.ticks_all(4);
    let (in_ground, lower) = ground(&mut field);
    assert_eq!(in_ground, InGround(false));
    assert!(lower < height - 0.2, "the arrow falls from rest: {lower}");
}

#[test]
fn prj_blk_002_an_arrow_that_something_moves_leaves_the_block() {
    let mut field = Field::new();
    let above = DVec3::new(8.5, 66.0, 12.5);
    let arrow = field.shoot(above, DVec3::NEG_Y * 3.0);
    let _ = field.server.ticks_all(5);
    let world = field.server.world();
    assert_eq!(world.get::<InGround>(arrow), Some(&InGround(true)));
    let write = BodyWrite::Position(above);
    world.write_message(BodyRequest::new(arrow, write));
    let _ = field.server.ticks_all(4);
    let world = field.server.world();
    assert_eq!(world.get::<InGround>(arrow), Some(&InGround(false)));
    let height = field.position(arrow).y;
    assert!(height < above.y, "the arrow falls from rest: {height}");
    let _ = field.server.ticks_all(20);
    let world = field.server.world();
    assert_eq!(world.get::<InGround>(arrow), Some(&InGround(true)));
}

#[test]
fn prj_blk_002_an_arrow_that_a_plugin_starts_again_keeps_the_lifetime_of_the_plugin() {
    let mut field = Field::new();
    let arrow = field.arrow_in_the_ground();
    field.resume(arrow, DVec3::Y).live_for(3);
    let _ = field.server.ticks_all(2);
    assert_eq!(field.in_ground(arrow), Some(InGround(false)));
    let _ = field.server.ticks_all(1);
    assert!(field.server.world().get_entity(arrow).is_err());
}

#[test]
fn prj_blk_002_an_arrow_that_a_plugin_starts_again_stops_at_its_next_hit() {
    for claimed in [false, true] {
        let mut field = Field::new();
        let arrow = field.arrow_in_the_ground();
        let bob = field.bob_at_target(GameMode::Creative);
        if claimed {
            field.server.world().insert_resource(Claims);
        }
        field.resume(arrow, FORWARD + DVec3::Y * 0.3);
        let _ = field.server.ticks_all(1);
        assert_eq!(field.in_ground(arrow), Some(InGround(false)));
        let hit = field.position(arrow);
        assert!(hit.z < field.position_of_player(bob).z, "{hit}");
        let _ = field.server.ticks_all(1);
        let moved = field.position(arrow) - hit;
        if claimed {
            assert_eq!(moved, DVec3::ZERO, "the arrow of the claimer stays");
        } else {
            assert!(moved.z < -0.2, "the arrow bounces: {moved}");
        }
    }
}

fn cleaners(app: &mut App) {
    app.add_observer(|claim: On<ProjectileHitClaim>, mut commands: Commands| {
        commands.entity(claim.hit().entity).despawn();
    });
}

#[test]
fn prj_blk_001_another_plugin_can_remove_the_arrow_at_the_hit() {
    let mut field = Field::with(cleaners);
    let arrow = field.shoot(DVec3::new(8.5, 66.0, 10.0), DVec3::NEG_Y * 3.0);
    let _ = field.server.ticks_all(3);
    assert!(field.server.world().get_entity(arrow).is_err());
}

#[derive(Component)]
struct Blue;

#[derive(Resource, Debug, Default, PartialEq, Eq)]
struct Blasts(usize);

fn teams(app: &mut App) {
    app.add_observer(
        |mut check: On<ProjectileHitCheck>, teams: Query<(), With<Blue>>| {
            let hit = check.hit();
            let owner = hit.owner.and_then(|owner| owner.entity);
            if let Struck::Entity(target) = hit.struck
                && teams.contains(target.entity)
                && owner.is_some_and(|owner| teams.contains(owner))
            {
                check.event_mut().deny();
            }
        },
    );
}

fn grenades(app: &mut App) {
    app.init_resource::<Blasts>().add_observer(
        |mut claim: On<ProjectileHitClaim>, mut blasts: ResMut<Blasts>, mut commands: Commands| {
            if claim.event_mut().claim() {
                blasts.0 += 1;
                commands.entity(claim.hit().entity).despawn();
            }
        },
    );
}

#[test]
fn prj_lib_002_a_denial_wins_over_a_claim_in_each_order_of_the_plugins() {
    let orders: [fn(&mut App); 2] = [
        |app| {
            teams(app);
            grenades(app);
        },
        |app| {
            grenades(app);
            teams(app);
        },
    ];
    for plugins in orders {
        let mut field = Field::with(plugins);
        let friend = field.pig();
        let bob = field.bob_at_target(GameMode::Survival);
        let archer = field.archer;
        let world = field.server.world();
        world.get_mut::<Transform>(bob).unwrap().translation = TARGET + DVec3::Z * 3.0;
        world.entity_mut(friend).insert(Blue);
        world.entity_mut(archer).insert(Blue);
        let _ = field.server.ticks_all(1);
        let before = (field.health(friend), field.health(bob));
        let arrow = field.shoot(START, FORWARD * 2.0);
        let _ = field.server.ticks_all(1);
        let world = field.server.world();
        assert_eq!(world.resource::<Blasts>(), &Blasts(1), "the enemy behind");
        assert!(world.get_entity(arrow).is_err());
        assert_eq!((field.health(friend), field.health(bob)), before);
    }
}

#[test]
fn prj_ent_002_a_friend_that_a_plugin_spares_takes_no_vanilla_damage() {
    let mut field = Field::with(teams);
    let friend = field.pig();
    let archer = field.archer;
    let world = field.server.world();
    world.entity_mut(friend).insert(Blue);
    world.entity_mut(archer).insert(Blue);
    let before = field.health(friend);
    let arrow = field.shoot(START, FORWARD);
    let _ = field.server.ticks_all(3);
    assert_eq!(field.health(friend), before);
    assert_eq!(field.velocity(friend), DVec3::ZERO);
    assert!(field.position(arrow).z > TARGET.z + 1.0);
}
