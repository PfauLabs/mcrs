use glam::DVec3;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{Baby, EntityScale};
use mcrs_minecraft_entity_visual::{
    EntityForm, KindData, KindTicks, Seat, SeatSlot, SeatVehicle, entity_box, entity_size,
};
use mcrs_minecraft_motion_state::{Rotation, Transform};
use mcrs_minecraft_pose::Pose;

const AT: DVec3 = DVec3::new(10.5, 64.0, -3.25);
const ONE: SeatSlot = SeatSlot { index: 0, count: 1 };

fn f(value: f32) -> f64 {
    f64::from(value)
}

fn up(y: f64) -> DVec3 {
    DVec3::new(0.0, y, 0.0)
}

fn form(kind: EntityType) -> EntityForm {
    EntityForm {
        kind_data: KindData::initial(kind),
        ..EntityForm::default()
    }
}

fn with(kind: EntityType, edit: impl FnOnce(&mut EntityForm)) -> (EntityType, EntityForm) {
    let mut form = form(kind);
    edit(&mut form);
    (kind, form)
}

fn plain(kind: EntityType) -> (EntityType, EntityForm) {
    (kind, form(kind))
}

fn seat_vehicle((kind, form): &(EntityType, EntityForm)) -> SeatVehicle<'static> {
    SeatVehicle {
        kind: *kind,
        form: *form,
        ticks: KindTicks::default(),
        walk: None,
    }
}

fn seat(
    vehicle: &(EntityType, EntityForm),
    yaw: f32,
    passenger: &(EntityType, EntityForm),
    slot: SeatSlot,
    game_time: i64,
) -> DVec3 {
    Seat::of(
        seat_vehicle(vehicle),
        &Transform::from_translation(AT).with_rotation(Rotation::new(yaw, 0.0)),
        game_time,
    )
    .position(seat_vehicle(passenger), slot)
}

fn check<const N: usize>(cases: [Case; N]) {
    for (name, vehicle, yaw, passenger, slot, offset) in cases {
        let actual = seat(&vehicle, yaw, &passenger, slot, 100);
        assert!(
            actual.abs_diff_eq(AT + offset, 1e-12),
            "{name}: {actual:?} is not {:?}",
            AT + offset,
        );
    }
}

type Case = (
    &'static str,
    (EntityType, EntityForm),
    f32,
    (EntityType, EntityForm),
    SeatSlot,
    DVec3,
);

#[test]
fn each_seat_is_the_turned_point_of_the_type_less_the_vehicle_point() {
    let stand = plain(EntityType::ArmorStand);
    check([
        (
            "a chicken at yaw 90 seats 0.1 toward +x",
            plain(EntityType::Chicken),
            90.0,
            stand,
            ONE,
            DVec3::new(0.1, 0.7, 0.0),
        ),
        (
            "a pig carries a baby happy ghast by its scaled vehicle point",
            plain(EntityType::Pig),
            0.0,
            with(EntityType::HappyGhast, |form| form.baby = Baby(true)),
            ONE,
            up(f(0.868_75)) - up(f(-0.5) * f(0.2375)),
        ),
        (
            "a baby piglin has the vehicle point of a baby zombie",
            plain(EntityType::Pig),
            0.0,
            with(EntityType::Piglin, |form| form.baby = Baby(true)),
            ONE,
            up(f(0.868_75)) - up(f(0.1875)),
        ),
        (
            "an adult piglin has its adult vehicle point",
            plain(EntityType::Pig),
            0.0,
            plain(EntityType::Piglin),
            ONE,
            up(f(0.868_75)) - up(f(0.7)),
        ),
    ]);
}

#[test]
fn an_interaction_carries_at_its_point_size() {
    let stand = plain(EntityType::ArmorStand);
    check([
        (
            "an interaction with no size entry carries at its position",
            plain(EntityType::Interaction),
            0.0,
            stand,
            ONE,
            DVec3::ZERO,
        ),
        (
            "an interaction with a size entry of 1.0 carries one block up",
            with(EntityType::Interaction, |form| {
                form.kind_data = Some(KindData::Interaction {
                    width: 1.0,
                    height: 1.0,
                    size_received: true,
                });
            }),
            0.0,
            stand,
            ONE,
            up(1.0),
        ),
        (
            "an interaction carries at the height of its entry",
            with(EntityType::Interaction, |form| {
                form.kind_data = Some(KindData::Interaction {
                    width: 1.0,
                    height: 2.0,
                    size_received: true,
                });
            }),
            0.0,
            stand,
            ONE,
            up(2.0),
        ),
    ]);
}

#[test]
fn the_entity_data_changes_the_box_and_the_points() {
    let stand = plain(EntityType::ArmorStand);
    check([
        (
            "a small armor stand carries at half its height",
            with(EntityType::ArmorStand, |form| form.baby = Baby(true)),
            0.0,
            stand,
            ONE,
            up(f(0.9875)),
        ),
        (
            "a marker armor stand carries at its position, also when small",
            with(EntityType::ArmorStand, |form| {
                form.baby = Baby(true);
                form.kind_data = Some(KindData::Marker(true));
            }),
            0.0,
            stand,
            ONE,
            DVec3::ZERO,
        ),
        (
            "a crouching mannequin carries at the crouching height",
            with(EntityType::Mannequin, |form| form.pose = Pose::Crouching),
            0.0,
            stand,
            ONE,
            up(f(1.5)),
        ),
        (
            "a swimming mannequin carries at the swimming height",
            with(EntityType::Mannequin, |form| form.pose = Pose::Swimming),
            0.0,
            stand,
            ONE,
            up(f(0.6)),
        ),
        (
            "a sleeping mannequin carries at the sleeping height",
            with(EntityType::Mannequin, |form| form.pose = Pose::Sleeping),
            0.0,
            stand,
            ONE,
            up(f(0.2)),
        ),
        (
            "a pufferfish with no puff entry has half its box",
            plain(EntityType::Pufferfish),
            0.0,
            stand,
            ONE,
            up(f(0.7) * f(0.5)),
        ),
        (
            "a shulker with no data carries at its full height",
            plain(EntityType::Shulker),
            0.0,
            stand,
            ONE,
            up(1.0),
        ),
        (
            "a phantom of the size 4 scales its point",
            with(EntityType::Phantom, |form| {
                form.kind_data = Some(KindData::Size(4));
            }),
            0.0,
            stand,
            ONE,
            up(f(0.3375) * f(1.6)),
        ),
    ]);
}

#[test]
fn the_vehicles_with_their_own_rule_place_each_passenger() {
    let stand = plain(EntityType::ArmorStand);
    check([
        (
            "a minecart seats a standing mannequin 0.4125 below",
            plain(EntityType::Minecart),
            0.0,
            plain(EntityType::Mannequin),
            ONE,
            up(f(0.1875)) - up(0.6),
        ),
        (
            "a boat seats an animal at the front",
            plain(EntityType::OakBoat),
            0.0,
            plain(EntityType::Pig),
            SeatSlot { index: 0, count: 2 },
            DVec3::new(0.0, 0.1875, f(0.4)),
        ),
        (
            "a boat seats a second passenger at the back",
            plain(EntityType::OakBoat),
            0.0,
            stand,
            SeatSlot { index: 1, count: 2 },
            DVec3::new(0.0, 0.1875, f(-0.6)),
        ),
        (
            "a horse that does not stand adds no term",
            plain(EntityType::Horse),
            0.0,
            stand,
            ONE,
            up(f(1.443_75)),
        ),
        (
            "a camel that stands with no transition anchors at 2",
            plain(EntityType::Camel),
            0.0,
            stand,
            ONE,
            DVec3::new(0.0, 2.0, f(0.5)),
        ),
        (
            "a spider on a narrower vehicle sits by its own rule",
            plain(EntityType::Pig),
            0.0,
            plain(EntityType::Spider),
            ONE,
            up(f(0.868_75)) - up(0.3125),
        ),
        (
            "a minecart seats a villager at its position",
            plain(EntityType::Minecart),
            0.0,
            plain(EntityType::Villager),
            ONE,
            DVec3::ZERO,
        ),
    ]);
}

#[test]
fn a_camel_before_the_first_set_time_starts_the_stand_transition() {
    let height = 1.43_f32;
    let gap = height - 0.2_f32;
    let low = height - gap;
    let anchor = (2.0 + f64::from(low - height)) as f32;
    let actual = seat(
        &plain(EntityType::Camel),
        0.0,
        &plain(EntityType::ArmorStand),
        ONE,
        0,
    );
    assert_eq!(actual, AT + DVec3::new(0.0, f(anchor), f(0.5)));
}

#[test]
fn the_stand_value_of_a_horse_lifts_the_seat_one_tick_late() {
    let mut ticks = KindTicks::default();
    let standing = KindData::HorseFlags(0x20);
    ticks.advance(&standing);
    let first = ticks.stand;
    assert_eq!(
        ticks.previous_stand, 0.0,
        "the first tick still seats at u = 0"
    );
    ticks.advance(&standing);
    assert_eq!(ticks.previous_stand, first);
    assert!(first > 0.0, "a standing horse raises u");
}

#[test]
fn the_eye_height_has_the_base_and_the_factors_of_the_box() {
    let size = EntitySize::new;
    let sleeping = |form: &mut EntityForm| form.pose = Pose::Sleeping;
    let sitting = |form: &mut EntityForm| form.pose = Pose::Sitting;
    let baby = |form: &mut EntityForm| form.baby = Baby(true);
    let cube = |n: i32| move |form: &mut EntityForm| form.kind_data = Some(KindData::Size(n));
    for (name, (kind, form), expected) in [
        (
            "a slime of the size 4",
            with(EntityType::Slime, cube(4)),
            size(0.52 * 4.0, 0.52 * 4.0, 0.325 * 4.0),
        ),
        (
            "a slime of the scale 4",
            with(EntityType::Slime, |form| form.scale = EntityScale(4.0)),
            size(0.52 * 4.0, 0.52 * 4.0, 0.325 * 4.0),
        ),
        (
            "a mob that sleeps, also when scaled",
            with(EntityType::Villager, |form| {
                form.pose = Pose::Sleeping;
                form.scale = EntityScale(2.0);
            }),
            size(0.2, 0.2, 0.2),
        ),
        (
            "TNT has no pose",
            with(EntityType::Tnt, sleeping),
            EntitySize::of(EntityType::Tnt),
        ),
        (
            "a mannequin that swims",
            with(EntityType::Mannequin, |form| form.pose = Pose::Swimming),
            size(0.6, 0.6, 0.4),
        ),
        (
            "a camel that sits",
            with(EntityType::Camel, sitting),
            size(1.7, 2.375 - 1.43, 0.845),
        ),
        (
            "a baby camel that sits",
            with(EntityType::Camel, |form| {
                sitting(form);
                baby(form);
            }),
            size(0.95, 0.425, 0.41),
        ),
        (
            "a sniffer that digs",
            with(EntityType::Sniffer, |form| {
                form.kind_data = Some(KindData::Digging(true));
            }),
            size(1.9, 1.75 - 0.4, 0.81),
        ),
        (
            "a warden that digs",
            with(EntityType::Warden, |form| form.pose = Pose::Digging),
            size(0.9, 1.0, 0.85),
        ),
        (
            "a baby pig",
            with(EntityType::Pig, baby),
            size(0.45, 0.45, 0.40625),
        ),
        (
            "a baby bee",
            with(EntityType::Bee, baby),
            size(0.55 * 0.5, 0.5 * 0.5, 0.3 * 0.5),
        ),
        (
            "a small armor stand",
            with(EntityType::ArmorStand, baby),
            size(0.25, 0.9875, 0.9875),
        ),
        (
            "a baby sulfur cube of the size 2",
            with(EntityType::SulfurCube, |form| {
                baby(form);
                cube(2)(form);
            }),
            entity_size(
                EntityType::SulfurCube,
                with(EntityType::SulfurCube, cube(2)).1,
                &KindTicks::default(),
            ),
        ),
    ] {
        assert_eq!(
            entity_size(kind, form, &KindTicks::default()),
            expected,
            "{name}"
        );
    }
}

#[test]
fn the_box_of_a_polar_bear_follows_its_stand_one_tick_late() {
    let kind = EntityType::PolarBear;
    let adult = EntitySize::of(kind);
    let standing = KindData::Standing(true);
    let mut ticks = KindTicks::default();
    ticks.advance(&standing);
    assert_eq!(entity_size(kind, form(kind), &ticks), adult);
    for _ in 0..6 {
        ticks.advance(&standing);
    }
    let expected = EntitySize::new(adult.width, adult.height * 2.0, adult.eye_height * 2.0);
    assert_eq!(entity_size(kind, form(kind), &ticks), expected);
}

#[test]
fn an_open_shulker_grows_away_from_its_attach_face() {
    let kind = EntityType::Shulker;
    let half = DVec3::new(0.5, 0.0, 0.5);
    let closed = Aabb::new(AT - half, AT + half + DVec3::Y);
    let open = KindTicks {
        peek: 1.0,
        ..KindTicks::default()
    };
    for (attach_face, ticks, expected) in [
        (Direction::Down, KindTicks::default(), closed),
        (Direction::Down, open, closed.expand_towards(DVec3::Y)),
        (Direction::Up, open, closed.expand_towards(-DVec3::Y)),
        (Direction::East, open, closed.expand_towards(-DVec3::X)),
    ] {
        let (kind, form) = with(kind, |form| {
            form.kind_data = Some(KindData::Shulker {
                attach_face,
                peek: 100,
            });
        });
        assert_eq!(
            entity_box(kind, form, &ticks, AT),
            expected,
            "{attach_face:?}"
        );
    }
}
