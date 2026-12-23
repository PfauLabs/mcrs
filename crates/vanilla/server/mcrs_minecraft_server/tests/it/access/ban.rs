use std::path::PathBuf;

use mcrs_minecraft_engine_access::{BanEntry, BanList};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_profile::offline_player_uuid;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_vanilla_access::AccessPlugin;

use crate::host_app::PlayServer;
use crate::support::{ADMIN, GAMEMASTER, access_server, failed, replies, reply, temp_file};

fn start(bans: BanList) -> PlayServer {
    access_server(AccessPlugin {
        banlist: bans,
        ..Default::default()
    })
}

fn default_reason() -> Text<Named> {
    reply("multiplayer.disconnect.banned.reason.default")
}

fn banned(name: &str, reason: Text<Named>) -> Text<Named> {
    Text::translate(
        "commands.ban.success",
        vec![name.to_owned().into_text(), reason],
    )
}

fn unbanned(name: &str) -> Text<Named> {
    Text::translate("commands.pardon.success", vec![name.to_owned().into_text()])
}

fn line(target: &str, source: &str, reason: Text<Named>) -> Text<Named> {
    Text::translate(
        "commands.banlist.entry",
        vec![
            target.to_owned().into_text(),
            source.to_owned().into_text(),
            reason,
        ],
    )
}

fn entry(name: &str) -> BanEntry {
    BanEntry::new(
        offline_player_uuid(name),
        name.to_owned(),
        "tester".to_owned(),
        None,
    )
}

#[test]
fn ban_cmd_001_ban_replies_with_the_default_reason_and_then_that_nothing_changed() {
    let mut server = start(BanList::default());
    let (admin, _) = server.join(ADMIN, "Admin");

    assert_eq!(
        replies(&mut server, admin, "ban blonline"),
        [banned("blonline", default_reason())]
    );

    server.ticks(admin, 1);
    assert_eq!(
        replies(&mut server, admin, "ban blonline"),
        [failed("commands.ban.failed")]
    );
}

#[test]
fn ban_cmd_001_ban_with_a_reason_takes_every_word_of_it() {
    let mut server = start(BanList::default());
    let (admin, _) = server.join(ADMIN, "Admin");

    assert_eq!(
        replies(&mut server, admin, "ban blreason griefing the spawn"),
        [banned(
            "blreason",
            "griefing the spawn".to_owned().into_text()
        )]
    );

    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    let entry = bans.get(&offline_player_uuid("blreason")).unwrap();
    assert_eq!(entry.reason.as_deref(), Some("griefing the spawn"));
}

#[test]
fn ban_cmd_001_pardon_replies_for_each_state() {
    let mut server = start(BanList::new([entry("blreason")]));
    let (admin, _) = server.join(ADMIN, "Admin");

    assert_eq!(
        replies(&mut server, admin, "pardon blreason"),
        [unbanned("blreason")]
    );

    server.ticks(admin, 1);
    assert_eq!(
        replies(&mut server, admin, "pardon blreason"),
        [failed("commands.pardon.failed")]
    );
}

#[test]
fn ban_cmd_003_ban_writes_the_file_with_the_name_of_the_player_as_the_source() {
    let path = temp_file("mcrs-ban-it", "ban");
    let mut server = start(BanList::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");

    replies(&mut server, admin, "ban blonline griefing");
    server.ticks(admin, 1);

    let read = BanList::read(&path);
    let entry = read.get(&offline_player_uuid("blonline")).unwrap();
    assert_eq!(entry.name, "blonline");
    assert_eq!(entry.source, "Admin");
    assert_eq!(entry.reason.as_deref(), Some("griefing"));
}

#[test]
fn ban_cmd_003_pardon_writes_the_file() {
    let path = temp_file("mcrs-ban-it", "pardon");
    let id = offline_player_uuid("blonline");
    std::fs::write(
        &path,
        format!(r#"[{{"uuid": "{id}", "name": "blonline"}}]"#),
    )
    .unwrap();
    let mut server = start(BanList::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");

    replies(&mut server, admin, "pardon blonline");
    server.ticks(admin, 1);

    assert_eq!(BanList::read(&path).entries().count(), 0);
}

#[test]
fn ban_cmd_003_a_command_that_changes_nothing_does_not_write_the_file() {
    let path = temp_file("mcrs-ban-it", "nothing");
    std::fs::write(&path, "[]").unwrap();
    let mut server = start(BanList::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");
    std::fs::write(&path, "kept").unwrap();

    replies(&mut server, admin, "pardon blonline");
    server.ticks(admin, 1);

    assert_eq!(std::fs::read_to_string(&path).unwrap(), "kept");
}

#[test]
fn ban_cmd_006_offline_name_keeps_case_and_takes_its_id() {
    let mut server = start(BanList::default());
    let (admin, _) = server.join(ADMIN, "Admin");

    assert_eq!(
        replies(&mut server, admin, "ban BlCaseOne"),
        [banned("BlCaseOne", default_reason())]
    );

    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&offline_player_uuid("BlCaseOne")).is_some());
    assert!(bans.get(&offline_player_uuid("blcaseone")).is_none());
}

#[test]
fn ban_cmd_006_each_case_is_its_own_ban_and_pardon_takes_the_exact_case() {
    let mut server = start(BanList::default());
    let (admin, _) = server.join(ADMIN, "Admin");
    replies(&mut server, admin, "ban BlCaseTwo");
    server.ticks(admin, 1);

    assert_eq!(
        replies(&mut server, admin, "ban blcasetwo"),
        [banned("blcasetwo", default_reason())]
    );
    server.ticks(admin, 1);

    assert_eq!(
        replies(&mut server, admin, "pardon blcasetwo"),
        [unbanned("blcasetwo")]
    );
    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&offline_player_uuid("BlCaseTwo")).is_some());
    assert!(bans.get(&offline_player_uuid("blcasetwo")).is_none());
}

fn expired_ban_file(test: &str, name: &str) -> PathBuf {
    let path = temp_file("mcrs-ban-it", test);
    let id = offline_player_uuid(name);
    std::fs::write(
        &path,
        format!(
            r#"[{{"uuid": "{id}", "name": "{name}", "expires": "2021-01-01 00:00:00 +0000", "reason": "old"}}]"#
        ),
    )
    .unwrap();
    path
}

#[test]
fn ban_exp_003_ban_replaces_an_expired_ban_in_the_list_and_the_file() {
    let path = expired_ban_file("exp_003", "blexpired");
    let mut server = start(BanList::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");

    assert_eq!(
        replies(&mut server, admin, "ban blexpired fresh"),
        [banned("blexpired", "fresh".to_owned().into_text())]
    );

    server.ticks(admin, 1);
    let id = offline_player_uuid("blexpired");
    let bans = server.app.world().resource::<BanList>();
    assert_eq!(bans.active(&id).unwrap().reason.as_deref(), Some("fresh"));
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains(r#""reason": "fresh""#), "{file}");
    assert!(file.contains(r#""expires": "forever""#), "{file}");
    assert!(!file.contains("2021"), "{file}");
}

#[test]
fn ban_exp_004_pardon_removes_an_expired_ban_with_the_usual_reply() {
    let path = expired_ban_file("exp_004", "blexpired");
    let mut server = start(BanList::read(&path));
    let (admin, _) = server.join(ADMIN, "Admin");

    assert_eq!(
        replies(&mut server, admin, "pardon blexpired"),
        [unbanned("blexpired")]
    );

    server.ticks(admin, 1);
    assert_eq!(
        server.app.world().resource::<BanList>().entries().count(),
        0
    );
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("blexpired")
    );
}

#[test]
fn ban_of_an_online_player_takes_its_profile_in_any_case() {
    let mut server = start(BanList::default());
    let (admin, _) = server.join(ADMIN, "Admin");
    let (_watcher, _) = server.join(GAMEMASTER, "Watcher");

    assert_eq!(
        replies(&mut server, admin, "ban wATCHER"),
        [banned("Watcher", default_reason())]
    );

    server.ticks(admin, 1);
    let bans = server.app.world().resource::<BanList>();
    assert_eq!(bans.get(&GAMEMASTER).unwrap().name, "Watcher");
}

#[test]
fn a_ban_reaches_the_copy_of_the_dimension_and_shows_in_the_list() {
    let mut server = start(BanList::default());
    let (admin, _) = server.join(ADMIN, "Admin");

    replies(&mut server, admin, "ban blonline");
    server.ticks(admin, 1);

    assert_eq!(
        replies(&mut server, admin, "banlist")[1],
        line("blonline", "Admin", default_reason())
    );
}

#[test]
fn each_command_requires_the_level_of_admins() {
    let mut server = start(BanList::new([entry("blbanned")]));
    let (gamemaster, _) = server.join(GAMEMASTER, "Gamemaster");

    for command in [
        "ban blother",
        "pardon blbanned",
        "banlist",
        "banlist players",
    ] {
        let unknown = replies(&mut server, gamemaster, command);
        assert_eq!(
            unknown.first(),
            Some(&failed("command.unknown.command")),
            "{command}: {unknown:?}"
        );
    }

    server.ticks(gamemaster, 1);
    let bans = server.app.world().resource::<BanList>();
    assert_eq!(bans.entries().count(), 1);
    assert!(bans.get(&offline_player_uuid("blbanned")).is_some());
}

#[test]
fn ban_of_an_online_name_takes_the_player_with_the_exact_case_first() {
    let (upper, lower) = (Uuid::from_u128(11), Uuid::from_u128(12));
    let mut server = start(BanList::default());
    let (admin, _) = server.join(ADMIN, "Admin");
    server.join(upper, "Wa");
    server.join(lower, "wa");

    replies(&mut server, admin, "ban wa");
    server.ticks(admin, 1);

    let bans = server.app.world().resource::<BanList>();
    assert!(bans.get(&lower).is_some());
    assert!(bans.get(&upper).is_none());
}
