#![cfg(test)]
mod attributes;
mod dimension_change;
mod entity_data;
mod in_water;
mod moving_entities;
mod packets;
mod passengers;
mod replay;
mod simulated_step;

use bevy_app::{App, FixedUpdate, PostUpdate, Update};
use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_minecraft_client_connection::{ConnectionEnd, close_connection_later};
use mcrs_minecraft_client_entity::{ClientEntityPlugin, InWaterPlugin, NetworkEntities};
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_client_session_fixtures::{receive, receive_together};
use mcrs_minecraft_engine_entity_motion::Kinematics;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::TickRun;
use mcrs_minecraft_entity_visual_frame::{RenderInputs, RenderInputsQuery};
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundAddEntity;
use mcrs_minecraft_protocol_field::{ByteAngle, LpVec3};
use mcrs_minecraft_server_ticking::ServerTicking;
use mcrs_minecraft_wire::{Encode, VarInt};
use uuid::Uuid;

pub struct Client {
    pub app: App,
    connection: Entity,
}

impl Client {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((ClientEntityPlugin, InWaterPlugin));
        let connection = app.world_mut().spawn(ConnectionState::Game).id();
        Self { app, connection }
    }

    pub fn receive<P: Packet + Encode>(&mut self, packet: P) {
        self.raise(packet);
        self.deliver();
    }

    pub fn deliver(&mut self) {
        self.app.world_mut().run_schedule(Update);
    }

    pub fn raise<P: Packet + Encode>(&mut self, packet: P) {
        receive(&mut self.app, self.connection, &packet).expect("the client reads the packet");
    }

    pub fn receive_frame<P: Packet + Encode>(&mut self, packets: &[P]) {
        receive_together(&mut self.app, self.connection, packets)
            .expect("the client reads each packet");
        self.deliver();
    }

    pub fn join(&mut self, joined: JoinedGame) {
        self.app
            .world_mut()
            .entity_mut(self.connection)
            .insert(joined);
    }

    pub fn tick(&mut self) {
        self.app.world_mut().run_schedule(FixedUpdate);
    }

    pub fn end_session(&mut self) {
        let world = self.app.world_mut();
        close_connection_later(world.commands(), self.connection, ConnectionEnd::Left);
        world.flush();
        world.run_schedule(Update);
        world.flush();
    }

    pub fn frame(&mut self) {
        self.app.world_mut().run_schedule(PostUpdate);
    }

    pub fn ticking(&self) -> ServerTicking {
        *self.app.world().resource::<ServerTicking>()
    }

    pub fn tick_run(&self, network_id: i32) -> TickRun {
        let entity = self.entity(network_id).expect("the entity was added");
        *self
            .app
            .world()
            .get::<TickRun>(entity)
            .expect("a client entity has its tick run")
    }

    pub fn entity(&self, network_id: i32) -> Option<Entity> {
        self.app
            .world()
            .resource::<NetworkEntities>()
            .get(network_id)
    }

    pub fn motion(&mut self, network_id: i32) -> BodyState {
        let entity = self.entity(network_id).expect("the entity was added");
        let mut query = self.app.world_mut().query::<Kinematics>();
        query
            .get(self.app.world(), entity)
            .expect("a simulated entity has a motion")
            .state()
    }

    pub fn inputs<T>(&mut self, network_id: i32, read: impl FnOnce(RenderInputs<'_>) -> T) -> T {
        let entity = self.entity(network_id).expect("the entity was added");
        let mut query = self.app.world_mut().query::<RenderInputsQuery>();
        let row = query
            .get(self.app.world(), entity)
            .expect("a client entity has its render inputs");
        read(RenderInputs::from(row))
    }
}

pub fn add_entity(
    id: i32,
    kind: EntityType,
    position: DVec3,
    yaw: f32,
    head_yaw: f32,
) -> ClientboundAddEntity {
    ClientboundAddEntity {
        id: VarInt(id),
        uuid: Uuid::from_u128(1),
        kind,
        pos: position,
        movement: LpVec3::default(),
        pitch: ByteAngle(0),
        yaw: ByteAngle::from_degrees(yaw),
        head_yaw: ByteAngle::from_degrees(head_yaw),
        data: VarInt(0),
    }
}
