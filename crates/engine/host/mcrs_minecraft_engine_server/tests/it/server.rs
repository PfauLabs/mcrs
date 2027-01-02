use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::empty_noise::empty_noise;
use bevy_app::{App, AppExit, Update};
use bevy_ecs::message::MessageWriter;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_engine_connection::BoundAddress;
use mcrs_minecraft_engine_server::{
    DataPack, DimensionWorldsPlugin, ServerCorePlugin, ServerNetworkPlugin, run_server_loop,
};
use mcrs_minecraft_engine_world::spawn_server_thread;
use mcrs_minecraft_network::join::{
    Configuration, ConfigurationStep, Cookies, Join, OnlineLogin, VanillaPack, client_information,
    log_in,
};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::configuration::{
    ServerboundClientInformation, ServerboundFinishConfiguration,
};
use mcrs_minecraft_protocol::handshake::{Intent, ServerboundHandshake};
use mcrs_minecraft_protocol::login::ServerboundHello;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_wire::{Bounded, VarInt};
use tokio::net::TcpStream;

pub async fn begin_login(
    address: SocketAddr,
    protocol_version: i32,
    name: &str,
) -> PacketIo<TcpStream> {
    let mut io = PacketIo::connect(address).await.unwrap();
    io.send_packet(&ServerboundHandshake {
        protocol_version: VarInt(protocol_version),
        server_address: Bounded(&address.ip().to_string()),
        server_port: address.port(),
        intent: Intent::Login,
    })
    .await
    .unwrap();
    io.send_packet(&ServerboundHello {
        username: Bounded(name),
        profile_id: Uuid::nil(),
    })
    .await
    .unwrap();
    io
}

pub fn server_app(worlds: DimensionWorldsPlugin, network: ServerNetworkPlugin) -> App {
    let mut app = App::new();
    add_server(&mut app, worlds, network);
    app
}

pub fn add_server(app: &mut App, worlds: DimensionWorldsPlugin, network: ServerNetworkPlugin) {
    app.insert_resource(empty_noise());
    app.add_plugins((
        core(),
        worlds,
        ServerNetworkPlugin {
            announce_on_lan: false,
            ..network
        },
    ));
}

pub fn core() -> ServerCorePlugin {
    ServerCorePlugin {
        owns_task_pools: false,
        asset_path: Some(
            std::fs::canonicalize("../../../..")
                .unwrap()
                .join("assets")
                .display()
                .to_string(),
        ),
        data_pack: DataPack::Pack(
            mcrs_minecraft_client_jar::installed_vanilla()
                .expect("the vanilla data pack is installed")
                .clone(),
        ),
        ..Default::default()
    }
}

pub fn join_request(address: SocketAddr, name: &str) -> Join {
    Join {
        server_address: address.ip().to_string(),
        server_port: address.port(),
        remote_addr: address,
        username: name.to_owned(),
        profile_id: Uuid::nil(),
        protocol_version: VERSION.protocol_version,
        view_distance: 2,
        holds_vanilla_pack: false,
        online: OnlineLogin::default(),
    }
}

pub struct RunningServer {
    pub address: SocketAddr,
    stop: Arc<AtomicBool>,
    finished: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl RunningServer {
    pub fn start(network: ServerNetworkPlugin) -> Self {
        Self::start_in(DimensionWorldsPlugin::default(), network)
    }

    pub fn start_in(worlds: DimensionWorldsPlugin, network: ServerNetworkPlugin) -> Self {
        let mut app = server_app(worlds, network);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        app.add_systems(Update, move |mut exit: MessageWriter<AppExit>| {
            if stopped.load(Ordering::Relaxed) {
                exit.write(AppExit::Success);
            }
        });
        let address = app.world().resource::<BoundAddress>().0;
        let (finished_send, finished) = std::sync::mpsc::channel();
        let thread = spawn_server_thread(app, move |app| {
            run_server_loop(app);
            finished_send.send(()).ok();
        })
        .expect("the server thread starts");
        Self {
            address,
            stop,
            finished,
            thread: Some(thread),
        }
    }

    pub async fn join(&self) -> PacketIo<TcpStream> {
        let mut io = PacketIo::connect(self.address).await.unwrap();
        let request = join_request(self.address, "Bot");
        log_in(&mut io, &request).await.unwrap();
        let information = client_information(request.view_distance);
        io.send_packet(&ServerboundClientInformation(information))
            .await
            .unwrap();
        let mut configuration = Configuration::default();
        let mut cookies = Cookies::default();
        loop {
            let (id, body) = io.recv_frame().await.unwrap();
            let step = configuration.read(id, &body, VanillaPack::Absent, &mut cookies, &mut io);
            let step = step.unwrap();
            io.flush().await.unwrap();
            match step {
                ConfigurationStep::Pending => {}
                ConfigurationStep::Finished(_) => break,
                ConfigurationStep::Refused(reason) => panic!("{reason:?}"),
            }
        }
        io.send_packet(&ServerboundFinishConfiguration)
            .await
            .unwrap();
        io
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.finished
            .recv_timeout(Duration::from_secs(30))
            .expect("the server did not stop after AppExit");
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
