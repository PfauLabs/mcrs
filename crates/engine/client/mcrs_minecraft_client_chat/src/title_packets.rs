use bevy::prelude::*;
use mcrs_minecraft_chat_client::{TitleShow, TitleTimes};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_item::{Text, server_text};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundClearTitles, ClientboundSetSubtitleText, ClientboundSetTitleText,
    ClientboundSetTitlesAnimation,
};
use mcrs_minecraft_registries::Named;

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct Titles(pub TitleShow<Text<Named>>);

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleTextChanged;

pub(crate) fn on_title_text(
    event: On<Received<ClientboundSetTitleText<'static>>>,
    mut titles: ResMut<Titles>,
    mut changed: MessageWriter<TitleTextChanged>,
) {
    if let Some(text) = event.packet().and_then(|packet| server_text(&packet.text)) {
        titles.0.set_title(text);
        changed.write(TitleTextChanged);
    }
}

pub(crate) fn on_subtitle_text(
    event: On<Received<ClientboundSetSubtitleText<'static>>>,
    mut titles: ResMut<Titles>,
    mut changed: MessageWriter<TitleTextChanged>,
) {
    if let Some(text) = event.packet().and_then(|packet| server_text(&packet.text)) {
        titles.0.set_subtitle(text);
        changed.write(TitleTextChanged);
    }
}

pub(crate) fn on_title_times(
    event: On<Received<ClientboundSetTitlesAnimation>>,
    mut titles: ResMut<Titles>,
) {
    if let Some(packet) = event.packet() {
        titles.0.set_times(TitleTimes {
            fade_in: packet.fade_in,
            stay: packet.stay,
            fade_out: packet.fade_out,
        });
    }
}

pub(crate) fn on_clear_titles(
    event: On<Received<ClientboundClearTitles>>,
    mut titles: ResMut<Titles>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    if packet.reset_times {
        titles.0.clear_and_reset_times();
    } else {
        titles.0.clear();
    }
}

pub(crate) fn title_show_runs(titles: Res<Titles>) -> bool {
    titles.0.ticks_left() > 0
}

pub(crate) fn advance_titles(mut titles: ResMut<Titles>) {
    titles.0.advance();
}

pub(crate) fn clear_session_titles(mut titles: ResMut<Titles>) {
    titles.set_if_neq(Titles::default());
}
