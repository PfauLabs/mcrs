use crate::received::{Trigger, Triggers};
use crate::table_counts::{Check, Fault, Malformed, TableCounts};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_nbt::{NbtBudget, NbtQuotaExceeded};
use mcrs_minecraft_protocol::configuration::ClientboundFinishConfiguration;
use mcrs_minecraft_protocol::configuration::ServerboundFinishConfiguration;
use mcrs_minecraft_protocol::game::ClientboundStartConfiguration;
use mcrs_minecraft_protocol::game::ServerboundConfigurationAcknowledged;
use mcrs_minecraft_protocol::handshake::ServerboundHandshake;
use mcrs_minecraft_protocol::login::ClientboundLoginFinished;
use mcrs_minecraft_protocol::login::ServerboundLoginAcknowledged;
use mcrs_minecraft_protocol::table::{
    Row, Table, configuration_clientbound, configuration_serverbound, game_clientbound,
    game_serverbound, handshake_serverbound, login_clientbound_26_3, login_clientbound_26_4,
    login_serverbound_26_3, login_serverbound_26_4, status_clientbound, status_serverbound,
};
use mcrs_minecraft_protocol::{ConnectionState, EndpointProfile, KeyForm, Packet, PacketSide};

#[derive(Clone, Copy, Debug)]
pub struct PlayTable {
    table: &'static Table,
    check: Check,
}

impl PlayTable {
    pub const fn new(table: &'static Table, check: Check) -> Self {
        Self { table, check }
    }
}

macro_rules! counts {
    ($($table:ident),*) => {
        vec![$(TableCounts::new(&$table::TABLE, $table::visit::<Triggers>),)*]
            .into_boxed_slice()
    };
}

#[derive(Resource, Debug)]
pub struct PacketDispatcher {
    side: PacketSide,
    tables: Box<[TableCounts]>,
    deferred: Vec<(ConnectionState, i32, Trigger)>,
    nbt_budget: NbtBudget,
}

impl PacketDispatcher {
    pub fn serverbound() -> Self {
        Self {
            side: PacketSide::Serverbound,
            tables: with_login(
                counts!(
                    handshake_serverbound,
                    status_serverbound,
                    configuration_serverbound,
                    game_serverbound
                ),
                PacketSide::Serverbound,
            ),
            deferred: Vec::new(),
            nbt_budget: NbtBudget::default(),
        }
    }

    pub fn clientbound() -> Self {
        Self {
            side: PacketSide::Clientbound,
            tables: with_login(
                counts!(
                    status_clientbound,
                    configuration_clientbound,
                    game_clientbound
                ),
                PacketSide::Clientbound,
            ),
            deferred: Vec::new(),
            nbt_budget: NbtBudget::default(),
        }
    }

    pub fn defer<R: Row>(mut self) -> Self {
        type P<R> = <R as Row>::Packet<'static>;
        if P::<R>::SIDE == self.side {
            self.deferred
                .push((P::<R>::STATE, P::<R>::ID, Trigger::of::<R>()));
        }
        self
    }

    pub fn with_play(mut self, play: PlayTable) -> Self {
        self.set_play(play);
        self
    }

    pub fn set_play(&mut self, play: PlayTable) {
        if play.table.side != self.side || play.table.state != ConnectionState::Game {
            return;
        }
        if let Some(counts) = self.counts_mut(EndpointProfile::NATIVE, ConnectionState::Game) {
            *counts = TableCounts::new(play.table, play.check);
        }
    }

    pub fn set_nbt_budget(&mut self, budget: NbtBudget) {
        self.nbt_budget = budget;
    }

    pub fn counts(&self, state: ConnectionState) -> Option<&TableCounts> {
        if state == ConnectionState::Login {
            return None;
        }
        self.counts_for(EndpointProfile::NATIVE, state)
    }

    pub fn counts_for(
        &self,
        profile: &EndpointProfile,
        state: ConnectionState,
    ) -> Option<&TableCounts> {
        self.tables
            .iter()
            .find(|counts| counts.serves(profile, state))
    }

    fn counts_mut(
        &mut self,
        profile: &EndpointProfile,
        state: ConnectionState,
    ) -> Option<&mut TableCounts> {
        self.tables
            .iter_mut()
            .find(|counts| counts.serves(profile, state))
    }

    pub fn dispatch(
        &mut self,
        state: ConnectionState,
        id: i32,
        body: &[u8],
    ) -> Result<Option<Trigger>, Malformed> {
        if state == ConnectionState::Login {
            return Err(Fault::unknown(id).uncounted());
        }
        self.dispatch_for(EndpointProfile::NATIVE, state, id, body)
    }

    pub fn dispatch_for(
        &mut self,
        profile: &EndpointProfile,
        state: ConnectionState,
        id: i32,
        body: &[u8],
    ) -> Result<Option<Trigger>, Malformed> {
        self.check(profile, state, id, body)
            .map_err(|fault| self.count(profile, state, fault))
    }

    pub fn check(
        &self,
        profile: &EndpointProfile,
        state: ConnectionState,
        id: i32,
        body: &[u8],
    ) -> Result<Option<Trigger>, Fault> {
        let Some(counts) = self.counts_for(profile, state) else {
            return Err(Fault::unknown(id));
        };
        let deferred = self
            .deferred
            .iter()
            .find(|(row_state, row, _)| *row_state == state && *row == id);
        if let Some(&(_, _, trigger)) = deferred {
            return Ok(Some(trigger));
        }
        if self.side != PacketSide::Serverbound {
            return counts.check(id, body);
        }
        let mut checked = Ok(None);
        let fits = mcrs_minecraft_nbt::with_nbt_budget(self.nbt_budget, || {
            checked = counts.check(id, body);
        })
        .is_ok();
        match checked {
            Ok(_) if !fits => Err(counts.undecodable(id, NbtQuotaExceeded)),
            checked => checked,
        }
    }

    pub fn count(
        &mut self,
        profile: &EndpointProfile,
        state: ConnectionState,
        fault: Fault,
    ) -> Malformed {
        match self.counts_mut(profile, state) {
            Some(counts) => counts.fail(fault),
            None => fault.uncounted(),
        }
    }

    pub fn ends_state(&self, state: ConnectionState, id: i32) -> bool {
        ENDS_STATE.contains(&(self.side, state, id))
    }
}

fn with_login(tables: Box<[TableCounts]>, side: PacketSide) -> Box<[TableCounts]> {
    let mut all = tables.into_vec();
    all.extend(EndpointProfile::rows().iter().map(|profile| {
        let (table, check): (&'static Table, Check) = match (side, profile.key_form()) {
            (PacketSide::Serverbound, KeyForm::Rsa) => (
                &login_serverbound_26_3::TABLE,
                login_serverbound_26_3::visit::<Triggers>,
            ),
            (PacketSide::Serverbound, KeyForm::X25519) => (
                &login_serverbound_26_4::TABLE,
                login_serverbound_26_4::visit::<Triggers>,
            ),
            (PacketSide::Clientbound, KeyForm::Rsa) => (
                &login_clientbound_26_3::TABLE,
                login_clientbound_26_3::visit::<Triggers>,
            ),
            (PacketSide::Clientbound, KeyForm::X25519) => (
                &login_clientbound_26_4::TABLE,
                login_clientbound_26_4::visit::<Triggers>,
            ),
        };
        TableCounts::of_login(profile, table, check)
    }));
    all.into_boxed_slice()
}

const fn ends<P: Packet>() -> (PacketSide, ConnectionState, i32) {
    (P::SIDE, P::STATE, P::ID)
}

const ENDS_STATE: [(PacketSide, ConnectionState, i32); 7] = [
    ends::<ServerboundHandshake>(),
    ends::<ServerboundLoginAcknowledged>(),
    ends::<ServerboundFinishConfiguration>(),
    ends::<ServerboundConfigurationAcknowledged>(),
    ends::<ClientboundLoginFinished>(),
    ends::<ClientboundFinishConfiguration>(),
    ends::<ClientboundStartConfiguration>(),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_counts::DECODER_EXCEPTION;
    use mcrs_minecraft_protocol::BodyError;
    use mcrs_minecraft_protocol::table::{Decoded, row_of};

    fn log(counts: &mut PacketDispatcher, id: i32, body: &[u8]) -> Option<String> {
        counts
            .dispatch(ConnectionState::Game, id, body)
            .expect_err("the frame is rejected")
            .log
    }

    #[test]
    fn every_rejected_frame_fails_and_only_the_first_increment_of_a_counter_is_logged() {
        let mut counts = PacketDispatcher::serverbound();
        let keep_alive = row_of(game_serverbound::NAMES, "keep_alive").unwrap();

        let line = log(&mut counts, keep_alive, &[1, 2]).expect("first failure is logged");
        assert!(line.starts_with("inbound packet: "), "{line}");
        assert!(line.contains("keep_alive"), "{line}");
        assert_eq!(log(&mut counts, keep_alive, &[1, 2]), None);
        assert_eq!(
            counts
                .counts(ConnectionState::Game)
                .unwrap()
                .failures(keep_alive as usize),
            2
        );

        let past = game_serverbound::NAMES.len() as i32;
        let line = log(&mut counts, past, &[]).expect("first unknown id is logged");
        assert!(line.starts_with("inbound packet: "), "{line}");
        assert!(line.contains(&past.to_string()), "{line}");
        assert_eq!(log(&mut counts, -1, &[]), None);
        assert_eq!(counts.counts(ConnectionState::Game).unwrap().unknown(), 2);
    }

    #[test]
    fn leftover_bytes_are_a_failure_of_the_row() {
        let mut counts = PacketDispatcher::serverbound();
        let keep_alive = row_of(game_serverbound::NAMES, "keep_alive").unwrap();
        assert!(
            counts
                .dispatch(ConnectionState::Game, keep_alive, &[0; 8])
                .is_ok_and(|trigger| trigger.is_some())
        );
        let line = log(&mut counts, keep_alive, &[0; 9]).unwrap();
        assert!(line.contains("1 bytes left over"), "{line}");
    }

    fn two_nbt(id: i32, r: &mut &[u8], _: &mut Triggers) -> Result<Decoded<Trigger>, BodyError> {
        use mcrs_minecraft_nbt::nbt_tag::NbtTag;
        use mcrs_minecraft_protocol::Decode;
        let first = NbtTag::decode(r);
        let second = NbtTag::decode(r);
        if id == 0 {
            let named = |error| BodyError {
                packet: "two_nbt",
                error,
            };
            first.map_err(named)?;
            second.map_err(named)?;
        }
        Ok(Decoded::NotImplemented("two_nbt"))
    }

    fn two_arrays(length: i32) -> Vec<u8> {
        let mut array = vec![mcrs_minecraft_nbt::BYTE_ARRAY_ID];
        array.extend_from_slice(&length.to_be_bytes());
        array.resize(array.len() + length as usize, 0);
        [array.clone(), array].concat()
    }

    #[test]
    fn the_network_nbt_of_one_packet_shares_one_budget_and_a_refusal_is_logged_once() {
        let mut counts = PacketDispatcher::serverbound()
            .with_play(PlayTable::new(&game_serverbound::TABLE, two_nbt));
        counts.set_nbt_budget(NbtBudget {
            bytes: 2_097_152,
            tags: 262_144,
        });
        let fits = two_arrays(1_048_576);
        let over = two_arrays(1_048_577);
        for _ in 0..2 {
            assert!(
                matches!(counts.dispatch(ConnectionState::Game, 0, &fits), Ok(None)),
                "each packet has a budget of its own"
            );
        }
        let refused = counts
            .dispatch(ConnectionState::Game, 0, &over)
            .expect_err("the packet is past the byte limit");
        assert!(
            refused.cause.starts_with(DECODER_EXCEPTION),
            "{}",
            refused.cause
        );
        assert!(
            refused.log.is_some(),
            "the first failure of a row is logged"
        );
        let again = counts
            .dispatch(ConnectionState::Game, 0, &over)
            .expect_err("the packet is past the byte limit");
        assert_eq!(again.log, None);

        let swallowed = counts
            .dispatch(ConnectionState::Game, 1, &over)
            .expect_err("a swallowed quota error is still a refusal");
        assert!(
            swallowed.cause.starts_with(DECODER_EXCEPTION),
            "{}",
            swallowed.cause
        );
        let line = swallowed.log.expect("the first failure of a row is logged");
        assert!(line.contains("exceeds its budget"), "{line}");
        assert_eq!(
            counts
                .dispatch(ConnectionState::Game, 1, &over)
                .expect_err("a swallowed quota error is still a refusal")
                .log,
            None
        );
        let failures = counts.counts(ConnectionState::Game).unwrap().failures(1);
        assert_eq!(failures, 2, "each refusal is counted under its row");

        counts.set_nbt_budget(NbtBudget {
            bytes: 1_000_000,
            tags: 262_144,
        });
        assert!(
            counts.dispatch(ConnectionState::Game, 0, &fits).is_err(),
            "the plugin byte limit applies"
        );
    }
}
