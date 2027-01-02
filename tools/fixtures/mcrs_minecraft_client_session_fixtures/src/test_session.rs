use bevy::app::Plugins;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_motion_state::Transform as PhysicsTransform;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_minecraft_wire::Encode;

use crate::login::OWN_PLAYER;
use crate::receive;

pub struct TestSession {
    pub app: App,
    pub player: Entity,
    pub connection: Entity,
}

impl TestSession {
    pub fn new<M>(plugins: impl Plugins<M>, player: impl Bundle) -> Self {
        let mut app = App::new();
        app.add_plugins(plugins)
            .insert_resource(CurrentRegistries::new(test_registries().clone()))
            .insert_resource(test_corpus().0.clone());
        let player = app.world_mut().spawn(player).id();
        let connection = app
            .world_mut()
            .spawn((
                ConnectionState::Game,
                JoinedGame {
                    player_id: OWN_PLAYER,
                    dimensions: Vec::new(),
                },
            ))
            .id();
        Self {
            app,
            player,
            connection,
        }
    }

    pub fn receive<P: Packet + Encode>(&mut self, packet: P) -> anyhow::Result<()> {
        receive(&mut self.app, self.connection, &packet)
    }

    pub fn insert(&mut self, bundle: impl Bundle) {
        self.app.world_mut().entity_mut(self.player).insert(bundle);
    }

    #[must_use]
    pub fn component<C: Component>(&self) -> Option<&C> {
        self.app.world().get::<C>(self.player)
    }

    pub fn ticks<R: Resource>(&mut self, input: R, ticks: usize) {
        self.app.insert_resource(input);
        for _ in 0..ticks {
            self.app.world_mut().run_schedule(FixedUpdate);
        }
    }

    #[must_use]
    pub fn position(&self) -> Option<DVec3> {
        self.component::<PhysicsTransform>()
            .map(|transform| transform.translation)
    }
}
