use bevy::prelude::*;
use mcrs_minecraft_client_player::{LocalMotion, LocalPlayerAvatar};
use mcrs_minecraft_client_session::{InSession, LocalPlayer};
use mcrs_minecraft_engine_entity_visual::{HostTick, host_living_entity};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::Invisible;
use mcrs_minecraft_entity_view::{
    EntitySlotSystems, EntityViews, FigureFrame, FigureView, FramePosed,
};
use mcrs_minecraft_entity_visual::{Living, Motion, TickRun};
use mcrs_minecraft_entity_visual_frame::{EntityLight, HostLight};
use mcrs_minecraft_motion_state::{Age, Rotation, Transform as PhysicsTransform};
use mcrs_minecraft_network::join::ServerProfile;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;
use uuid::Uuid;

use mcrs_minecraft_gui_scene::GuiPointer;
use mcrs_minecraft_gui_scene::GuiSize;
use mcrs_minecraft_gui_screen::FigurePlacementSystems;
use mcrs_minecraft_gui_screen::ShowsFigure;
use mcrs_minecraft_gui_screen::TopScreen;

use crate::figure_projection;

const FULL_LIGHT: EntityLight = EntityLight { block: 15, sky: 15 };

pub struct InventoryFigurePlugin;

impl Plugin for InventoryFigurePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(spawn_inventory_figure)
            .add_systems(PostUpdate, follow_local_player.before(EntitySlotSystems));
        app.add_systems(
            PostUpdate,
            pose_inventory_figure
                .after(FigurePlacementSystems)
                .before(EntitySlotSystems)
                .run_if(
                    resource_exists::<FigureView>.and_then(
                        any_match_filter::<Changed<ShowsFigure>>
                            .or_else(any_match_filter::<Added<TopScreen>>)
                            .or_else(any_component_removed::<ShowsFigure>)
                            .or_else(any_component_removed::<TopScreen>)
                            .or_else(
                                any_match_filter::<(With<TopScreen>, With<ShowsFigure>)>.and_then(
                                    resource_changed::<GuiPointer>
                                        .or_else(resource_changed::<GuiSize>)
                                        .or_else(
                                            any_match_filter::<(
                                                With<LocalPlayer>,
                                                Or<(Changed<Invisible>, Changed<LocalMotion>)>,
                                            )>,
                                        ),
                                ),
                            ),
                    ),
                ),
        );
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InventoryFigure;

#[must_use]
pub(crate) fn inventory_figure(uuid: Uuid) -> Option<impl Bundle> {
    let host = host_living_entity(EntityType::Player, uuid, PhysicsTransform::default())?;
    Some((
        host,
        InventoryFigure,
        HostTick::Held,
        EntityViews::FIGURE,
        FramePosed,
        HostLight,
        FULL_LIGHT,
    ))
}

pub(crate) fn spawn_inventory_figure(
    event: On<Received<ClientboundLogin>>,
    profiles: Query<&ServerProfile>,
    figures: Query<(), With<InventoryFigure>>,
    mut commands: Commands,
) {
    if !figures.is_empty() {
        return;
    }
    let Some(figure) = profiles
        .get(event.entity)
        .ok()
        .and_then(|profile| inventory_figure(profile.id))
    else {
        return;
    };
    commands.spawn((figure, InSession(event.entity)));
}

type FollowedChanged = Or<(Changed<Age>, Changed<TickRun>, Changed<Living>)>;

fn follow_local_player(
    avatar: Single<
        (&Age, &TickRun, &Living),
        (
            With<LocalPlayerAvatar>,
            Without<InventoryFigure>,
            FollowedChanged,
        ),
    >,
    mut figures: Query<(&mut Age, &mut TickRun, &mut Living), With<InventoryFigure>>,
) {
    let (&age, &run, living) = avatar.into_inner();
    for (mut figure_age, mut figure_run, mut figure) in &mut figures {
        *figure_age = age;
        figure_run.set_if_neq(run);
        figure.walk = living.walk;
        figure.hurt_time = living.hurt_time;
    }
}

pub(crate) fn pose_inventory_figure(
    top: Option<Single<&ShowsFigure, With<TopScreen>>>,
    size: Res<GuiSize>,
    pointer: Res<GuiPointer>,
    player: Query<(Option<&Invisible>, Option<&LocalMotion>), With<LocalPlayer>>,
    mut figures: Query<
        (
            Entity,
            &mut Living,
            &mut PhysicsTransform,
            &mut Motion,
            &Pose,
        ),
        (With<InventoryFigure>, Without<LocalPlayer>),
    >,
    mut view: ResMut<FigureView>,
    mut commands: Commands,
) {
    let shown = player.single().ok().and_then(|(invisible, motion)| {
        let placement = top.as_deref().and_then(|figure| figure.0)?;
        (!invisible.is_some_and(|invisible| invisible.0)).then_some((placement, motion))
    });
    let Some((placement, motion)) = shown else {
        view.set_if_neq(FigureView(None));
        return;
    };
    let pose = motion.map_or(Pose::Standing, |motion| motion.0.pose);
    let points = figure_projection::figure_points(placement, pose.player_dimensions());
    let angles = figure_projection::figure_angles(points.eye, pointer.point().ivec2().as_vec2());
    let frame = FigureFrame {
        clip_from_figure: figure_projection::clip_from_figure(
            points.feet,
            angles.tilt,
            size.framebuffer,
            size.scale,
            placement.units_per_block,
        ),
        lights: figure_projection::figure_lights(angles.tilt),
    };
    view.set_if_neq(FigureView(Some(frame)));

    let body_yaw = -angles.turn;
    let head_yaw = 2.0 * body_yaw;
    let pitch = -angles.tilt;
    for (figure, mut living, mut transform, mut motion, &held) in &mut figures {
        if held != pose {
            commands.entity(figure).insert(pose);
        }
        if living.body_yaw != body_yaw || living.head_yaw != head_yaw {
            living.body_yaw = body_yaw;
            living.previous_body_yaw = body_yaw;
            living.head_yaw = head_yaw;
            living.previous_head_yaw = head_yaw;
        }
        let turned = transform.with_rotation(Rotation::new(transform.rotation.yaw(), pitch));
        if transform.set_if_neq(turned) {
            motion.previous.rotation = turned.rotation;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figure_projection::SURVIVAL_FIGURE_AT_ORIGIN;
    use mcrs_minecraft_client_entity::ClientEntityPlugin;
    use mcrs_minecraft_client_session_fixtures::{OWN_PLAYER, TestSession};
    use mcrs_minecraft_entity_visual::HURT_TICKS;
    use mcrs_minecraft_gui_screen::{GuiScreenPlugin, ScreenEntry, ScreenReplace};
    use mcrs_minecraft_protocol::VarInt;
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundDamageEvent;

    #[test]
    fn the_figure_view_follows_the_figure_of_the_top_screen() {
        let mut app = App::new();
        app.add_plugins((GuiScreenPlugin, InventoryFigurePlugin))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<FigureView>()
            .init_resource::<GuiPointer>()
            .insert_resource(GuiSize {
                width: 427,
                height: 240,
                scale: 1,
                framebuffer: UVec2::new(427, 240),
            });
        let world = app.world_mut();
        world.spawn(LocalPlayer);
        let entry = ScreenEntry {
            replace: ScreenReplace::None,
        };
        let inventory = world
            .spawn((entry, ShowsFigure(Some(SURVIVAL_FIGURE_AT_ORIGIN))))
            .id();
        let shown = |app: &mut App| {
            app.update();
            app.world().resource::<FigureView>().0.is_some()
        };
        assert!(shown(&mut app), "the inventory on top");
        let chat = app.world_mut().spawn(entry).id();
        assert!(!shown(&mut app), "a screen without a figure on top");
        app.world_mut().despawn(chat);
        assert!(shown(&mut app), "the inventory on top again");
        app.world_mut().despawn(inventory);
        assert!(!shown(&mut app), "the inventory closed");
    }

    #[test]
    fn the_figure_has_the_clock_and_the_walk_of_the_local_player() {
        let mut session =
            TestSession::new((InventoryFigurePlugin, ClientEntityPlugin), LocalPlayer);
        let mut living = Living::default();
        living.walk.advance(1.0, 1.0);
        let world = session.app.world_mut();
        let avatar = world
            .spawn((
                host_living_entity(EntityType::Player, Uuid::nil(), PhysicsTransform::default())
                    .unwrap(),
                LocalPlayerAvatar,
            ))
            .insert((Age::new(100), living))
            .id();
        let figure = world.spawn(inventory_figure(Uuid::nil()).unwrap()).id();
        session
            .receive(ClientboundDamageEvent {
                entity_id: VarInt(OWN_PLAYER),
                damage_type: VarInt(0),
                cause_entity_id: VarInt(0),
                direct_entity_id: VarInt(0),
                source_position: None,
            })
            .unwrap();
        let clock = |app: &App, entity: Entity| {
            let entity = app.world().entity(entity);
            let living = entity.get::<Living>().unwrap();
            (
                entity.get::<Age>().unwrap().get(),
                *entity.get::<TickRun>().unwrap(),
                living.walk,
                living.hurt_time,
            )
        };
        for tick in [HostTick::Alone, HostTick::Stopped, HostTick::Stopped] {
            let app = &mut session.app;
            app.world_mut().entity_mut(avatar).insert(tick);
            app.world_mut().run_schedule(FixedUpdate);
            app.update();
            assert_eq!(clock(app, figure), clock(app, avatar), "{tick:?}");
        }
        let figure = session.app.world().get::<Living>(figure).unwrap();
        assert_eq!(figure.hurt_time, HURT_TICKS - 1);
    }

    #[test]
    fn the_figure_of_a_session_ends_with_the_session() {
        let mut world = World::new();
        world.add_observer(spawn_inventory_figure);
        let session = world
            .spawn(ServerProfile {
                id: Uuid::nil(),
                username: "host".to_owned(),
            })
            .id();
        for _ in 0..2 {
            world.trigger(Received::<ClientboundLogin>::new(
                session,
                Vec::new().into(),
            ));
            world.flush();
        }
        let mut figures = world.query_filtered::<(), With<InventoryFigure>>();
        assert_eq!(figures.iter(&world).count(), 1, "a second login keeps it");
        world.despawn(session);
        assert_eq!(figures.iter(&world).count(), 0);
    }
}
