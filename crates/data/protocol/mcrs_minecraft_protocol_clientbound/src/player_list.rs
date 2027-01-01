use std::borrow::Cow;

use bitfield_struct::bitfield;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::{Result, VarInt};
use mcrs_minecraft_protocol_field::player::ChatSession;
use mcrs_minecraft_text::RawText;
use mcrs_minecraft_wire::{Decode, Encode, Sink};
use uuid::Uuid;

#[bitfield(u8)]
#[derive(Encode, Decode)]
pub struct PlayerListActions {
    pub add_player: bool,
    pub initialize_chat: bool,
    pub update_game_mode: bool,
    pub update_listed: bool,
    pub update_latency: bool,
    pub update_display_name: bool,
    pub update_list_order: bool,
    pub update_hat: bool,
}

#[derive(Clone, Default, Debug)]
pub struct PlayerListEntry<'a> {
    pub player_uuid: Uuid,
    pub username: &'a str,
    pub properties: Cow<'a, [Property]>,
    pub chat_session: Option<ChatSession<'a>>,
    pub listed: bool,
    pub ping: i32,
    pub game_mode: GameMode,
    pub display_name: Option<RawText<'a>>,
    pub list_order: i32,
    pub show_hat: bool,
}

impl<'a> PlayerListEntry<'a> {
    pub(crate) fn encode_row(&self, actions: PlayerListActions, out: &mut impl Sink) -> Result<()> {
        self.player_uuid.encode(out)?;
        if actions.add_player() {
            self.username.encode(out)?;
            self.properties.encode(out)?;
        }
        if actions.initialize_chat() {
            self.chat_session.encode(out)?;
        }
        if actions.update_game_mode() {
            self.game_mode.encode(out)?;
        }
        if actions.update_listed() {
            self.listed.encode(out)?;
        }
        if actions.update_latency() {
            VarInt(self.ping).encode(out)?;
        }
        if actions.update_display_name() {
            self.display_name.encode(out)?;
        }
        if actions.update_list_order() {
            VarInt(self.list_order).encode(out)?;
        }
        if actions.update_hat() {
            self.show_hat.encode(out)?;
        }
        Ok(())
    }

    pub(crate) fn decode_row(actions: PlayerListActions, input: &mut &'a [u8]) -> Result<Self> {
        let mut entry = Self {
            player_uuid: Uuid::decode(input)?,
            ..Self::default()
        };
        if actions.add_player() {
            entry.username = <&str>::decode(input)?;
            entry.properties = Cow::decode(input)?;
        }
        if actions.initialize_chat() {
            entry.chat_session = Option::decode(input)?;
        }
        if actions.update_game_mode() {
            entry.game_mode = GameMode::decode(input)?;
        }
        if actions.update_listed() {
            entry.listed = bool::decode(input)?;
        }
        if actions.update_latency() {
            entry.ping = VarInt::decode(input)?.0;
        }
        if actions.update_display_name() {
            entry.display_name = Option::decode(input)?;
        }
        if actions.update_list_order() {
            entry.list_order = VarInt::decode(input)?.0;
        }
        if actions.update_hat() {
            entry.show_hat = bool::decode(input)?;
        }
        Ok(entry)
    }
}
