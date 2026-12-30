use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Command, Query, ResMut};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_END};
use mcrs_minecraft_engine_player_state::{
    EntityTeleportChange, EntityTeleportRequest, EntityTeleported, Place, TeleportRefusal,
};
use mcrs_minecraft_motion_state::{OnGround, Rotation, Transform, Velocity};
use mcrs_minecraft_protocol::uuid::Uuid;

use crate::host_app::{self, PlayServer};

#[derive(Clone, Copy, Debug)]
enum Victim {
    Player,
    Mob,
}

#[derive(Clone, Copy, Debug)]
enum Observer {
    Watches,
    Cancels,
}

type Outcome = Result<(), TeleportRefusal>;

#[derive(Clone, Debug, PartialEq)]
struct Shown {
    from: Place,
    transform: Transform,
    on_ground: OnGround,
}

#[derive(Resource, Default)]
struct Teleports(Vec<Shown>);

fn watch(world: &mut World) {
    world.init_resource::<Teleports>();
    world.add_observer(
        |teleported: On<EntityTeleported>,
         moved: Query<(&Transform, &OnGround)>,
         mut teleports: ResMut<Teleports>| {
            let (&transform, &on_ground) = moved.get(teleported.entity).unwrap();
            teleports.0.push(Shown {
                from: teleported.from.clone(),
                transform,
                on_ground,
            });
        },
    );
}

fn shown_in(server: &mut PlayServer, dim: Entity) -> Vec<Shown> {
    std::mem::take(&mut server.world_in(dim).resource_mut::<Teleports>().0)
}

fn start(observer: Observer) -> (PlayServer, Entity, Entity) {
    let mut server = PlayServer::start_in(
        host_app::make_host_app(),
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        &[],
        0,
    );
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    let (anchor, _) = server.join(Uuid::from_u128(1), "Walker");
    watch(server.world_in(end));
    let world = server.world();
    watch(world);
    if let Observer::Cancels = observer {
        world.add_observer(|mut change: On<EntityTeleportChange>| change.cancelled = true);
    }
    (server, end, anchor)
}

#[test]
fn a_teleport_is_told_once_where_the_entity_is_after_its_move() {
    const REFUSED: Outcome = Err(TeleportRefusal::OtherDimension);
    const CANCELLED: Outcome = Err(TeleportRefusal::Cancelled);
    let cases = [
        (Victim::Player, OVERWORLD, Observer::Watches, Ok(())),
        (Victim::Mob, OVERWORLD, Observer::Watches, Ok(())),
        (Victim::Player, THE_END, Observer::Watches, Ok(())),
        (Victim::Mob, THE_END, Observer::Watches, REFUSED),
        (Victim::Player, OVERWORLD, Observer::Cancels, CANCELLED),
        (Victim::Mob, OVERWORLD, Observer::Cancels, CANCELLED),
        (Victim::Player, THE_END, Observer::Cancels, CANCELLED),
    ];
    for (victim, dimension, observer, expected) in cases {
        let case = format!("{victim:?} to {dimension:?}, {observer:?}");
        let (mut server, end, anchor) = start(observer);
        let overworld = server.dim;
        let player = server.player(anchor);
        let world = server.world();
        let entity = match victim {
            Victim::Player => player,
            Victim::Mob => world
                .spawn((Transform::default(), Velocity::default()))
                .id(),
        };
        world.entity_mut(entity).insert(OnGround(false));
        let from = Place {
            dimension: OVERWORLD.to_buf(),
            transform: *world.get::<Transform>(entity).unwrap(),
        };
        let to = Place {
            dimension: dimension.to_buf(),
            transform: Transform {
                translation: DVec3::new(20.5, 90.0, -3.5),
                rotation: Rotation::new(90.0, 10.0),
            },
        };
        let pending = host_app::pending_teleport(world, entity);

        let outcome = EntityTeleportRequest {
            dimension: Some(to.dimension.clone()),
            ..EntityTeleportRequest::to(entity, to.transform)
        }
        .apply(world);

        assert_eq!(outcome, expected.map(|()| to.clone()), "{case}");
        if expected.is_err() {
            assert_eq!(world.get(entity), Some(&from.transform), "{case}");
            assert_eq!(world.get(entity), Some(&OnGround(false)), "{case}");
            assert_eq!(host_app::pending_teleport(world, entity), pending, "{case}");
        }
        let changes = expected.is_ok() && to.dimension != from.dimension;
        let told = expected.map(|()| Shown {
            from,
            transform: to.transform,
            on_ground: OnGround(true),
        });
        let (here, there): (Vec<Shown>, Vec<Shown>) = told.into_iter().partition(|_| !changes);
        assert_eq!(shown_in(&mut server, overworld), here, "{case}");
        server.ticks(anchor, 3);
        assert_eq!(shown_in(&mut server, overworld), [], "{case}");
        assert_eq!(shown_in(&mut server, end), there, "{case}");
        let resides = if changes { end } else { overworld };
        assert!(server.player_in(resides, anchor).is_some(), "{case}");
    }
}
