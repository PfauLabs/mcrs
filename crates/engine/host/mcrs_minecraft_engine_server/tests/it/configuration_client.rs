use std::net::SocketAddr;
use std::time::Duration;

use bevy_app::App;
use mcrs_minecraft_engine_server::{DimensionWorldsPlugin, ServerNetworkPlugin};
use mcrs_minecraft_network::join::{Configuration, VanillaPack};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::common::{ResourcePack, ResourcePackPush, ResourcePackStatus};
use mcrs_minecraft_protocol::configuration;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{Decode, Packet, WritePacket};
use mcrs_minecraft_text::Text;
use tokio::net::TcpStream;

use crate::pre_game_pass::logged_in;
use crate::server::{RunningServer, server_app};

pub const TIMEOUT: Duration = Duration::from_secs(60);
const QUIET: Duration = Duration::from_millis(300);

pub struct Client {
    pub io: PacketIo<TcpStream>,
    configuration: Configuration,
}

#[derive(Debug, PartialEq)]
pub enum Configured {
    Push(ResourcePackPush),
    Disconnect(Text),
    Finished,
}

impl Client {
    pub async fn join(address: SocketAddr, name: &str) -> Self {
        Self {
            io: logged_in(address, name).await.unwrap(),
            configuration: Configuration::default(),
        }
    }

    pub async fn configured(&mut self) -> Configured {
        loop {
            let (id, body) = self.io.recv_frame().await.unwrap();
            if id == configuration::ClientboundResourcePackPush::ID {
                assert!(
                    !self.configuration.tags.is_empty(),
                    "RPO-CFG-001: the step starts after `update_tags`"
                );
                let push = configuration::ClientboundResourcePackPush::decode(&mut &body[..]);
                return Configured::Push(push.unwrap().0);
            }
            if id == configuration::ClientboundDisconnect::ID {
                let packet = configuration::ClientboundDisconnect::decode(&mut &body[..]);
                return Configured::Disconnect(packet.unwrap().reason);
            }
            let finished = self
                .configuration
                .read(id, &body, VanillaPack::Held, &mut self.io)
                .unwrap();
            self.io.flush().await.unwrap();
            if finished.is_some() {
                return Configured::Finished;
            }
        }
    }

    pub async fn answer(&mut self, id: Uuid, status: ResourcePackStatus) {
        let answer = ResourcePack { id, status };
        self.io
            .send_packet(&configuration::ServerboundResourcePack(answer))
            .await
            .unwrap();
    }

    pub async fn answer_at_once(&mut self, answers: [(Uuid, ResourcePackStatus); 2]) {
        for (id, status) in answers {
            let answer = configuration::ServerboundResourcePack(ResourcePack { id, status });
            self.io.write_packet_fallible(&answer).unwrap();
        }
        self.io.flush().await.unwrap();
    }

    pub async fn is_quiet(&mut self) -> bool {
        tokio::time::timeout(QUIET, self.configured())
            .await
            .is_err()
    }

    pub async fn game_packet<P: Packet>(&mut self) -> Vec<u8> {
        loop {
            let (id, body) = self.io.recv_frame().await.unwrap();
            if id == P::ID {
                return body.to_vec();
            }
        }
    }
}

pub fn app() -> App {
    server_app(
        DimensionWorldsPlugin::default(),
        ServerNetworkPlugin::embedded(),
    )
}

pub fn with_client(app: App, test: impl AsyncFnOnce(SocketAddr)) {
    let server = RunningServer::start_app(app);
    let address = server.address;
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        tokio::time::timeout(TIMEOUT, test(address))
            .await
            .expect("the client ends within the timeout");
    });
    server.stop();
}
