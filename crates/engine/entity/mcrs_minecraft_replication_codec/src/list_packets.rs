use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::{Encode, Packet, Result, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_protocol_clientbound::player_list::{PlayerListActions, PlayerListEntry};
use mcrs_minecraft_replication::{PlayerProfile, record};
use std::borrow::Cow;
use std::io::Write;
use uuid::Uuid;

const ALL_ACTIONS: PlayerListActions = PlayerListActions::new()
    .with_add_player(true)
    .with_initialize_chat(true)
    .with_update_game_mode(true)
    .with_update_listed(true)
    .with_update_latency(true)
    .with_update_display_name(true)
    .with_update_list_order(true)
    .with_update_hat(true);
const JOIN_PACKET_BUDGET: usize = 512 * 1024;
const MAX_HEADER_BYTES: usize = 2 * VarInt::MAX_SIZE + 1;
const MAX_STATE_BYTES: usize = 3 * VarInt::MAX_SIZE + 3;

#[derive(Clone, Debug)]
pub struct ListedProfile(Box<[u8]>);

#[derive(Clone, Copy, Debug)]
pub struct ListedState {
    pub game_mode: GameMode,
    pub latency: i32,
    pub hat: bool,
}

impl ListedProfile {
    pub fn encode(uuid: Uuid, username: &str, properties: &[Property]) -> Result<Self> {
        let mut bytes = Vec::new();
        uuid.encode(&mut bytes)?;
        username.encode(&mut bytes)?;
        properties.encode(&mut bytes)?;
        PlayerListEntry::default().chat_session.encode(&mut bytes)?;
        Ok(Self(bytes.into_boxed_slice()))
    }
}

impl ListedState {
    fn encode(self, mut w: impl Write) -> Result<()> {
        let unset = PlayerListEntry::default();
        self.game_mode.encode(&mut w)?;
        true.encode(&mut w)?;
        VarInt(self.latency).encode(&mut w)?;
        unset.display_name.encode(&mut w)?;
        VarInt(unset.list_order).encode(&mut w)?;
        self.hat.encode(&mut w)
    }
}

#[must_use]
pub fn latency_entry(uuid: Uuid, latency: i32) -> PlayerListEntry<'static> {
    PlayerListEntry {
        player_uuid: uuid,
        ping: latency,
        ..Default::default()
    }
}

pub fn join_packets<'a>(
    mut entries: impl Iterator<Item = (&'a ListedProfile, ListedState)> + Clone,
) -> Result<Vec<Bytes>> {
    let mut packets = Vec::new();
    loop {
        let mut size = 0_usize;
        let count = entries
            .clone()
            .take_while(|(profile, _)| {
                let fits = size < JOIN_PACKET_BUDGET;
                if fits {
                    size = size.saturating_add(profile.0.len() + MAX_STATE_BYTES);
                }
                fits
            })
            .count();
        if count == 0 {
            return Ok(packets);
        }
        packets.push(full_entries(entries.by_ref().take(count), count, size)?);
    }
}

pub fn entry_packet(profile: &ListedProfile, state: ListedState) -> Result<Bytes> {
    let size = profile.0.len() + MAX_STATE_BYTES;
    full_entries(core::iter::once((profile, state)), 1, size)
}

fn full_entries<'a>(
    entries: impl Iterator<Item = (&'a ListedProfile, ListedState)>,
    count: usize,
    size: usize,
) -> Result<Bytes> {
    let mut bytes = BytesMut::with_capacity(MAX_HEADER_BYTES + size).writer();
    VarInt(ClientboundPlayerInfoUpdate::ID).encode(&mut bytes)?;
    ALL_ACTIONS.into_bits().encode(&mut bytes)?;
    VarInt(count as i32).encode(&mut bytes)?;
    for (profile, state) in entries {
        bytes.get_mut().put_slice(&profile.0);
        state.encode(&mut bytes)?;
    }
    Ok(bytes.into_inner().freeze())
}

pub fn game_mode_packet(uuid: Uuid, game_mode: GameMode) -> Result<Bytes> {
    encode(&ClientboundPlayerInfoUpdate {
        actions: PlayerListActions::new().with_update_game_mode(true),
        entries: Cow::Borrowed(&[PlayerListEntry {
            player_uuid: uuid,
            game_mode,
            ..Default::default()
        }]),
    })
}

pub fn unlisted_packet(uuid: Uuid) -> Result<Bytes> {
    encode(&ClientboundPlayerInfoUpdate {
        actions: PlayerListActions::new()
            .with_update_game_mode(true)
            .with_update_listed(true),
        entries: Cow::Borrowed(&[PlayerListEntry {
            player_uuid: uuid,
            game_mode: GameMode::Survival,
            listed: false,
            ..Default::default()
        }]),
    })
}

pub fn hat_packet(uuid: Uuid, hat: bool) -> Result<Bytes> {
    encode(&ClientboundPlayerInfoUpdate {
        actions: PlayerListActions::new().with_update_hat(true),
        entries: Cow::Borrowed(&[PlayerListEntry {
            player_uuid: uuid,
            show_hat: hat,
            ..Default::default()
        }]),
    })
}

pub fn latency_packet(entries: &[PlayerListEntry<'_>]) -> Result<Bytes> {
    encode(&ClientboundPlayerInfoUpdate {
        actions: PlayerListActions::new().with_update_latency(true),
        entries: Cow::Borrowed(entries),
    })
}

pub fn remove_packet(uuid: Uuid) -> Result<Bytes> {
    encode(&ClientboundPlayerInfoRemove {
        players: vec![uuid],
    })
}

pub(crate) fn profile_record(uuid: Uuid, profile: &PlayerProfile) -> Result<Bytes> {
    record(&ClientboundPlayerInfoUpdate {
        actions: PlayerListActions::new().with_add_player(true),
        entries: Cow::Borrowed(&[PlayerListEntry {
            player_uuid: uuid,
            username: &profile.username,
            properties: Cow::Borrowed(&profile.properties),
            ..Default::default()
        }]),
    })
}

fn encode<P: Packet + Encode>(packet: &P) -> Result<Bytes> {
    let mut bytes = BytesMut::new().writer();
    packet.encode_with_id(&mut bytes)?;
    Ok(bytes.into_inner().freeze())
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_protocol::Decode;

    use super::*;

    #[test]
    fn a_list_above_the_budget_goes_in_packets_that_hold_each_entry_once() {
        let skin = Property {
            name: "textures".to_owned(),
            value: "s".repeat(30_000),
            signature: Some("g".repeat(684)),
        };
        let players: Vec<(ListedProfile, ListedState)> = (0..50_u32)
            .map(|number| {
                let profile = ListedProfile::encode(
                    Uuid::from_u128(number.into()),
                    &format!("Player{number}"),
                    core::slice::from_ref(&skin),
                );
                let state = ListedState {
                    game_mode: if number % 2 == 0 {
                        GameMode::Survival
                    } else {
                        GameMode::Creative
                    },
                    latency: i32::try_from(number).unwrap() * 100,
                    hat: number % 3 == 0,
                };
                (profile.unwrap(), state)
            })
            .collect();
        let largest = players.iter().map(|(profile, _)| profile.0.len()).max();

        let packets =
            join_packets(players.iter().map(|(profile, state)| (profile, *state))).unwrap();

        assert_eq!(packets.len(), 3, "1.5 MB of entries");
        let mut next = 0_u32;
        for packet in &packets {
            assert!(
                packet.len() <= JOIN_PACKET_BUDGET + largest.unwrap() + MAX_STATE_BYTES,
                "at most one entry above the budget"
            );
            let mut body = &packet[..];
            assert_eq!(
                VarInt::decode(&mut body).unwrap().0,
                ClientboundPlayerInfoUpdate::ID
            );
            let update = ClientboundPlayerInfoUpdate::decode(&mut body).unwrap();
            assert!(body.is_empty(), "the count covers every entry");
            assert_eq!(update.actions.into_bits(), ALL_ACTIONS.into_bits());
            for entry in update.entries.iter() {
                let state = players[next as usize].1;
                assert_eq!(entry.player_uuid, Uuid::from_u128(next.into()));
                assert_eq!(entry.username, format!("Player{next}"));
                assert_eq!(entry.properties[..], *core::slice::from_ref(&skin));
                assert_eq!(
                    (entry.game_mode, entry.ping, entry.show_hat),
                    (state.game_mode, state.latency, state.hat)
                );
                next += 1;
            }
        }
        assert_eq!(next, 50);
    }
}
