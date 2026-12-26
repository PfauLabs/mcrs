use bytes::buf::Writer;
use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::{ConnectionState, Encode, Packet, PacketSide, Result, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerInfoRemove, ClientboundPlayerInfoUpdate,
};
use mcrs_minecraft_protocol_clientbound::player_list::{PlayerListActions, PlayerListEntry};
use mcrs_minecraft_replication::{Listing, PlayerProfile};
use mcrs_minecraft_tab_list::{Field, Fields};
use mcrs_minecraft_text::RawText;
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
const PROFILE_ACTIONS: PlayerListActions = PlayerListActions::new().with_add_player(true);
const JOIN_PACKET_BUDGET: usize = 512 * 1024;
const MAX_HEADER_BYTES: usize = 2 * VarInt::MAX_SIZE + 1;
const MAX_BARE_PROFILE_BYTES: usize = 16 + 2;
const MAX_STATE_BYTES: usize = 3 * VarInt::MAX_SIZE + 4;

#[derive(Clone, Debug)]
pub struct ListedProfile {
    head: Box<[u8]>,
    properties: ProfileProperties,
}

#[derive(Clone, Copy, Debug)]
pub enum RowProfile<'a> {
    Player(&'a ListedProfile),
    Made { skin: Option<&'a ProfileProperties> },
}

#[derive(Clone, Copy, Debug)]
pub struct ListedRow<'a> {
    pub uuid: Uuid,
    pub profile: RowProfile<'a>,
    pub listing: Listing,
    pub game_mode: GameMode,
    pub latency: i32,
    pub display_name: Option<&'a RawText<'static>>,
    pub order: i32,
    pub hat: bool,
}

impl ListedProfile {
    pub fn new(uuid: Uuid, username: &str, properties: ProfileProperties) -> Result<Self> {
        let mut head = Vec::new();
        uuid.encode(&mut head)?;
        username.encode(&mut head)?;
        Ok(Self {
            head: head.into_boxed_slice(),
            properties,
        })
    }

    #[must_use]
    pub fn properties(&self) -> &ProfileProperties {
        &self.properties
    }

    fn size(&self) -> usize {
        self.head.len() + self.properties.as_bytes().len()
    }

    fn encode(&self, mut w: impl Write) -> Result<()> {
        w.write_all(&self.head)?;
        self.properties.encode(w)
    }
}

impl RowProfile<'_> {
    fn size(&self) -> usize {
        match self {
            Self::Player(profile) => profile.size(),
            Self::Made { skin } => {
                MAX_BARE_PROFILE_BYTES + skin.map_or(0, |skin| skin.as_bytes().len())
            }
        }
    }

    fn encode(&self, uuid: Uuid, mut w: impl Write) -> Result<()> {
        match self {
            Self::Player(profile) => profile.encode(&mut w)?,
            Self::Made { skin } => {
                uuid.encode(&mut w)?;
                "".encode(&mut w)?;
                match skin {
                    Some(skin) => skin.encode(&mut w)?,
                    None => ProfileProperties::default().encode(&mut w)?,
                }
            }
        }
        PlayerListEntry::default().chat_session.encode(w)
    }
}

impl ListedRow<'_> {
    fn size(&self) -> usize {
        let name = self.display_name.map_or(0, |name| name.as_bytes().len());
        self.profile.size() + name + MAX_STATE_BYTES
    }

    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.profile.encode(self.uuid, &mut w)?;
        self.game_mode.encode(&mut w)?;
        (self.listing == Listing::Listed).encode(&mut w)?;
        VarInt(self.latency).encode(&mut w)?;
        self.display_name.map(RawText::reborrow).encode(&mut w)?;
        VarInt(self.order).encode(&mut w)?;
        self.hat.encode(&mut w)
    }
}

pub fn full_rows<'a>(
    rows: impl Iterator<Item = ListedRow<'a>> + Clone,
    send: impl FnMut(Bytes),
) -> Result<()> {
    let encode = |row: ListedRow<'a>, w: &mut Writer<BytesMut>| row.encode(w);
    in_packets(ALL_ACTIONS, rows, ListedRow::size, encode, send)
}

pub fn profile_rows<'a>(
    profiles: impl Iterator<Item = &'a ListedProfile> + Clone,
    send: impl FnMut(Bytes),
) -> Result<()> {
    let size = |profile: &&ListedProfile| profile.size();
    let encode = |profile: &ListedProfile, w: &mut Writer<BytesMut>| profile.encode(w);
    in_packets(PROFILE_ACTIONS, profiles, size, encode, send)
}

fn in_packets<T>(
    actions: PlayerListActions,
    mut rows: impl Iterator<Item = T> + Clone,
    size_of: impl Fn(&T) -> usize,
    encode: impl Fn(T, &mut Writer<BytesMut>) -> Result<()>,
    mut send: impl FnMut(Bytes),
) -> Result<()> {
    loop {
        let mut size = 0_usize;
        let count = rows
            .clone()
            .take_while(|row| {
                let fits = size < JOIN_PACKET_BUDGET;
                if fits {
                    size = size.saturating_add(size_of(row));
                }
                fits
            })
            .count();
        if count == 0 {
            return Ok(());
        }
        let mut bytes = BytesMut::with_capacity(MAX_HEADER_BYTES + size).writer();
        VarInt(ClientboundPlayerInfoUpdate::ID).encode(&mut bytes)?;
        actions.into_bits().encode(&mut bytes)?;
        VarInt(count as i32).encode(&mut bytes)?;
        for row in rows.by_ref().take(count) {
            encode(row, &mut bytes)?;
        }
        send(bytes.into_inner().freeze());
    }
}

pub fn changed_rows<'a>(
    fields: Fields,
    rows: impl Iterator<Item = ListedRow<'a>>,
) -> Result<Bytes> {
    let actions = PlayerListActions::new()
        .with_update_game_mode(fields.contains(Field::GameMode))
        .with_update_latency(fields.contains(Field::Latency))
        .with_update_display_name(fields.contains(Field::Name))
        .with_update_list_order(fields.contains(Field::Order))
        .with_update_hat(fields.contains(Field::Hat));
    let entries = rows
        .map(|row| PlayerListEntry {
            player_uuid: row.uuid,
            game_mode: row.game_mode,
            ping: row.latency,
            display_name: row.display_name.map(RawText::reborrow),
            list_order: row.order,
            show_hat: row.hat,
            ..Default::default()
        })
        .collect();
    encode(&ClientboundPlayerInfoUpdate { actions, entries })
}

#[derive(Clone, Copy, Debug)]
pub struct UnlistedPlayer {
    pub uuid: Uuid,
    pub game_mode: GameMode,
}

pub fn unlisted_packet(players: impl Iterator<Item = UnlistedPlayer>) -> Result<Bytes> {
    let entries = players
        .map(|player| PlayerListEntry {
            player_uuid: player.uuid,
            game_mode: player.game_mode,
            listed: false,
            ..Default::default()
        })
        .collect();
    encode(&ClientboundPlayerInfoUpdate {
        actions: PlayerListActions::new()
            .with_update_game_mode(true)
            .with_update_listed(true),
        entries,
    })
}

pub fn remove_packet(players: &[Uuid]) -> Result<Bytes> {
    let mut bytes = BytesMut::new().writer();
    VarInt(ClientboundPlayerInfoRemove::ID).encode(&mut bytes)?;
    players.encode(&mut bytes)?;
    Ok(bytes.into_inner().freeze())
}

#[derive(Debug)]
pub(crate) struct AddProfile<'a> {
    pub(crate) uuid: Uuid,
    pub(crate) profile: &'a PlayerProfile,
}

impl Packet for AddProfile<'_> {
    const ID: i32 = ClientboundPlayerInfoUpdate::ID;
    const NAME: &'static str = ClientboundPlayerInfoUpdate::NAME;
    const SIDE: PacketSide = ClientboundPlayerInfoUpdate::SIDE;
    const STATE: ConnectionState = ClientboundPlayerInfoUpdate::STATE;
}

impl Encode for AddProfile<'_> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        PROFILE_ACTIONS.into_bits().encode(&mut w)?;
        VarInt(1).encode(&mut w)?;
        self.uuid.encode(&mut w)?;
        self.profile.username.encode(&mut w)?;
        self.profile.properties.encode(w)
    }
}

fn encode<P: Packet + Encode>(packet: &P) -> Result<Bytes> {
    let mut bytes = BytesMut::new().writer();
    packet.encode_with_id(&mut bytes)?;
    Ok(bytes.into_inner().freeze())
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_item_shape::NoNames;
    use mcrs_minecraft_item_shape_codec::write_text;
    use mcrs_minecraft_profile::Property;
    use mcrs_minecraft_protocol::Decode;
    use mcrs_minecraft_text::Text;

    use super::*;

    #[test]
    fn a_list_above_the_budget_goes_in_packets_that_hold_each_entry_once() {
        let skin = Property {
            name: "textures".to_owned(),
            value: "s".repeat(30_000),
            signature: Some("g".repeat(684)),
        };
        let profiles: Vec<ListedProfile> = (0..50_u32)
            .map(|number| {
                ListedProfile::new(
                    Uuid::from_u128(number.into()),
                    &format!("Player{number}"),
                    ProfileProperties::encode(core::slice::from_ref(&skin)).unwrap(),
                )
                .unwrap()
            })
            .collect();
        let name: Text = Text::text("A name");
        let name = raw_text(&name);
        let rows: Vec<ListedRow<'_>> = profiles
            .iter()
            .zip(0_i32..)
            .map(|(profile, number)| ListedRow {
                uuid: Uuid::from_u128(number.unsigned_abs().into()),
                profile: RowProfile::Player(profile),
                listing: Listing::Listed,
                game_mode: if number % 2 == 0 {
                    GameMode::Survival
                } else {
                    GameMode::Creative
                },
                latency: number * 100,
                display_name: (number % 5 == 0).then_some(&name),
                order: number - 25,
                hat: number % 3 == 0,
            })
            .collect();
        let largest = rows.iter().map(ListedRow::size).max();

        let mut packets = Vec::new();
        full_rows(rows.iter().copied(), |packet| packets.push(packet)).unwrap();

        assert_eq!(packets.len(), 3, "1.5 MB of entries");
        let mut next = 0_u32;
        for packet in &packets {
            assert!(
                packet.len() <= JOIN_PACKET_BUDGET + largest.unwrap(),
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
                let row = &rows[next as usize];
                assert_eq!(entry.player_uuid, Uuid::from_u128(next.into()));
                assert_eq!(entry.username, format!("Player{next}"));
                assert_eq!(entry.properties[..], *core::slice::from_ref(&skin));
                assert_eq!(
                    (entry.game_mode, entry.ping, entry.show_hat),
                    (row.game_mode, row.latency, row.hat)
                );
                assert_eq!(
                    (entry.display_name.as_ref(), entry.list_order),
                    (row.display_name, row.order)
                );
                next += 1;
            }
        }
        assert_eq!(next, 50);
    }

    fn raw_text(text: &Text) -> RawText<'static> {
        let mut scratch = Vec::new();
        write_text(text, &NoNames, &mut scratch)
            .expect("the text encodes")
            .into_owned()
    }
}
