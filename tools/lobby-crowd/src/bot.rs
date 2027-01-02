use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use mcrs_minecraft_network::identity;
use mcrs_minecraft_network::join::{
    Configuration, ConfigurationStep, Cookies, Join, OnlineLogin, VanillaPack, client_information,
    log_in,
};
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_protocol::common::{Brand, ServerboundPayload};
use mcrs_minecraft_protocol::configuration::{
    ServerboundClientInformation, ServerboundCustomPayload, ServerboundFinishConfiguration,
};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{CompressionThreshold, WritePacket};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundCommandSuggestion;
use mcrs_minecraft_wire::{Bounded, VarInt};
use tokio::time::MissedTickBehavior;

use crate::crowd::{Crowd, Order};
use crate::inbox::Inbox;
use crate::lent::Lent;
use crate::link::{ShapedRead, ShapedStream};
use crate::play::{Client, Heard};
use crate::schedule::{Dice, Stream};
use crate::speech::Speech;
use crate::walk::Walk;
use mcrs_minecraft_lobby_scenario::micros;
use mcrs_minecraft_lobby_scenario::{JoinKind, JoinRecord, Probe};

const TICK: Duration = Duration::from_millis(50);
const LOGIN_LIMIT: Duration = Duration::from_secs(30);
const JOIN_ATTEMPTS: usize = 3;
const REJOIN_DELAY: Duration = Duration::from_secs(1);
const SPAWN_VIEW_DISTANCE: u8 = 2;

struct Session {
    stream: ShapedStream,
    speech: Speech,
    record: JoinRecord,
}

#[derive(Clone)]
pub struct Bot {
    pub crowd: Arc<Crowd>,
    pub number: usize,
    pub turn: usize,
}

impl Bot {
    pub async fn live(mut self, scheduled: Instant, kind: JoinKind) {
        let mut scheduled = scheduled;
        let mut kind = kind;
        loop {
            tokio::time::sleep_until(scheduled.into()).await;
            let Some(session) = self.join(scheduled, kind).await else {
                self.crowd
                    .lost(self.number, "the bot gave up its join".to_owned());
                return;
            };
            self.crowd.set_online(self.number, true);
            let ended = self.play(session).await;
            self.crowd.set_online(self.number, false);
            match ended {
                Ok(Order::Rejoin) => {}
                Ok(Order::Leave | Order::Stay) => return,
                Err(error) => {
                    self.crowd.lost(self.number, format!("{error:#}"));
                    return;
                }
            }
            scheduled = Instant::now() + REJOIN_DELAY;
            kind = JoinKind::Rejoin;
            self.turn += 1;
        }
    }

    fn dice(&self, stream: Stream) -> Dice {
        let index = self.number + self.turn * self.crowd.scenario.most_players();
        Dice::new(self.crowd.scenario.seed, stream, index)
    }

    async fn join(&self, scheduled: Instant, kind: JoinKind) -> Option<Session> {
        let clock = self.crowd.clock;
        let mut record = JoinRecord {
            bot: self.number,
            protocol: self.crowd.protocol(self.number),
            kind,
            scheduled_us: clock.at(scheduled),
            started_us: clock.now(),
            connected_us: None,
            login_us: None,
            configured_us: None,
            play_us: None,
            position_us: None,
            spawn_us: None,
            loaded_us: None,
            columns: 0,
            failures: Vec::new(),
        };
        for _ in 0..JOIN_ATTEMPTS {
            let attempt = tokio::time::timeout(LOGIN_LIMIT, self.connect(&mut record));
            let failure = match attempt.await {
                Ok(Ok((stream, speech))) => {
                    return Some(Session {
                        stream,
                        speech,
                        record,
                    });
                }
                Ok(Err(error)) => format!("{error:#}"),
                Err(_) => "the login took too long".to_owned(),
            };
            record.failures.push(failure);
            tokio::time::sleep(REJOIN_DELAY).await;
        }
        self.crowd.joined(record);
        None
    }

    async fn connect(&self, record: &mut JoinRecord) -> anyhow::Result<(ShapedStream, Speech)> {
        let crowd = &self.crowd;
        let clock = crowd.clock;
        let speech = Speech::of(record.protocol)?;
        let stream = crowd
            .link()
            .connect(crowd.address, self.dice(Stream::Jitter))
            .await
            .context("connect")?;
        record.connected_us = Some(clock.now());
        let (lent, returned) = Lent::new(stream);
        let mut io = PacketIo::new(lent);
        let join = Join {
            server_address: crowd.address.ip().to_string(),
            server_port: crowd.address.port(),
            remote_addr: crowd.address,
            username: format!("b{:04x}_{}", std::process::id() & 0xffff, self.number),
            profile_id: Uuid::nil(),
            protocol_version: record.protocol,
            view_distance: crowd.scenario.crowd.view_distance,
            holds_vanilla_pack: true,
            online: OnlineLogin::default(),
        };
        log_in(&mut io, &join).await.context("login")?;
        record.login_us = Some(clock.now());
        io.write_packet(&ServerboundCustomPayload::from(ServerboundPayload::Brand(
            Brand {
                brand: identity::BRAND,
            },
        )));
        io.write_packet(&ServerboundClientInformation(client_information(
            join.view_distance,
        )));
        io.flush().await?;
        let mut collected = Configuration::default();
        let mut cookies = Cookies::default();
        loop {
            let (id, body) = io.recv_frame().await.context("configuration")?;
            let id = speech.configuration_id(id);
            let step = collected
                .read(id, &body, VanillaPack::Held, &mut cookies, &mut io)
                .context("configuration")?;
            match step {
                ConfigurationStep::Pending => {}
                ConfigurationStep::Finished(_) => break,
                ConfigurationStep::Refused(reason) => {
                    anyhow::bail!("the server ended the configuration: {reason:?}")
                }
            }
            io.flush().await?;
        }
        io.write_packet(&ServerboundFinishConfiguration);
        io.flush().await?;
        record.configured_us = Some(clock.now());
        drop(io);
        let stream = returned.await.context("the login kept the connection")?;
        Ok((stream, speech))
    }

    async fn play(&self, session: Session) -> anyhow::Result<Order> {
        let crowd = &self.crowd;
        let settings = &crowd.scenario.crowd;
        let walk = Walk::new(settings, self.dice(Stream::Behaviour));
        let threshold = CompressionThreshold(crowd.scenario.server.compression_threshold);
        let (mut reader, writer) = session.stream.split();
        let mut inbox = Inbox::new(threshold);
        let mut client = Client::new(writer, session.speech, threshold, walk);
        let mut watch = Watch::new(session.record, settings.view_distance);
        let probes = self.number < settings.observers && self.turn == 0;
        let mut prober = probes.then(Prober::default);
        let ended = self
            .run(
                &mut reader,
                &mut inbox,
                &mut client,
                &mut watch,
                prober.as_mut(),
            )
            .await;
        if let Some(prober) = prober {
            crowd.probed(prober.sent);
        }
        if let Some(mut record) = watch.record.take() {
            record.failures.push("the session ended first".to_owned());
            crowd.joined(record);
        }
        if ended.is_ok() {
            client.leave(reader).await;
        }
        ended
    }

    async fn run(
        &self,
        reader: &mut ShapedRead,
        inbox: &mut Inbox,
        client: &mut Client,
        watch: &mut Watch,
        mut prober: Option<&mut Prober>,
    ) -> anyhow::Result<Order> {
        let crowd = &self.crowd;
        let mut ticks = tokio::time::interval(TICK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Burst);
        loop {
            tokio::select! {
                scheduled = ticks.tick() => {
                    let scheduled = scheduled.into_std();
                    crowd.ticked(micros(scheduled.elapsed()));
                    let order = crowd.take_order(self.number);
                    if order != Order::Stay {
                        return Ok(order);
                    }
                    self.turn(client, prober.as_deref_mut(), scheduled)?;
                    client.flush().await?;
                }
                read = inbox.fill(reader) => {
                    read.context("the server ended the connection")?;
                    self.hear(inbox, client, watch, prober.as_deref_mut())?;
                }
            }
        }
    }

    fn hear(
        &self,
        inbox: &mut Inbox,
        client: &mut Client,
        watch: &mut Watch,
        mut prober: Option<&mut Prober>,
    ) -> anyhow::Result<()> {
        let crowd = &self.crowd;
        let at = Instant::now();
        while let Some(packet) = inbox.next(crowd.heads(), |id| client.wanted(id))? {
            crowd.received(packet.id, packet.len);
            let heard = client.answer(&packet, at)?;
            if watch.hear(heard, client, crowd) {
                client.loaded()?;
            }
            if let (Heard::Suggestions { at, id }, Some(prober)) = (heard, prober.as_deref_mut()) {
                prober.answer(id, crowd.clock.at(at));
            }
        }
        Ok(())
    }

    fn turn(
        &self,
        client: &mut Client,
        prober: Option<&mut Prober>,
        scheduled: Instant,
    ) -> anyhow::Result<()> {
        let crowd = &self.crowd;
        crowd.sees(self.number, client.players.len());
        if let Some(prober) = prober
            && client.is_placed()
        {
            prober.ask(client, crowd.clock.at(scheduled))?;
        }
        client.end_tick(&crowd.scenario.crowd)
    }
}

struct Watch {
    record: Option<JoinRecord>,
    view_distance: u8,
}

impl Watch {
    fn new(record: JoinRecord, view_distance: u8) -> Self {
        Self {
            record: Some(record),
            view_distance,
        }
    }

    fn hear(&mut self, heard: Heard, client: &Client, crowd: &Crowd) -> bool {
        let Some(record) = &mut self.record else {
            return false;
        };
        let at = match heard {
            Heard::Login { at } => {
                record.play_us = Some(crowd.clock.at(at));
                return false;
            }
            Heard::Placed { at } => {
                record.position_us.get_or_insert(crowd.clock.at(at));
                at
            }
            Heard::Columns { at } => at,
            Heard::Suggestions { .. } | Heard::Nothing => return false,
        };
        let held = client.columns.len();
        record.columns = u32::try_from(held).unwrap_or(u32::MAX);
        let spawn = square(self.view_distance.min(SPAWN_VIEW_DISTANCE));
        if record.position_us.is_some() && held >= spawn {
            record.spawn_us.get_or_insert(crowd.clock.at(at));
        }
        if held >= square(self.view_distance) && client.view_radius >= self.view_distance.into() {
            record.loaded_us.get_or_insert(crowd.clock.at(at));
        }
        let is_done = record.loaded_us.is_some() && record.position_us.is_some();
        if is_done && let Some(record) = self.record.take() {
            crowd.joined(record);
        }
        is_done
    }
}

fn square(view_distance: u8) -> usize {
    let side = usize::from(view_distance) * 2 + 1;
    side * side
}

#[derive(Default)]
struct Prober {
    sent: Vec<Probe>,
    answered: usize,
}

impl Prober {
    fn ask(&mut self, client: &mut Client, scheduled_us: u64) -> anyhow::Result<()> {
        self.sent.push(Probe {
            scheduled_us,
            answered_us: 0,
        });
        client.say(&ServerboundCommandSuggestion {
            id: VarInt(i32::try_from(self.sent.len())?),
            text: Bounded("/"),
        })
    }

    fn answer(&mut self, id: i32, at_us: u64) {
        let upto = usize::try_from(id).unwrap_or(0).min(self.sent.len());
        let unanswered = self.sent.iter_mut().take(upto).skip(self.answered);
        for probe in unanswered {
            probe.answered_us = at_us;
        }
        self.answered = self.answered.max(upto);
    }
}
