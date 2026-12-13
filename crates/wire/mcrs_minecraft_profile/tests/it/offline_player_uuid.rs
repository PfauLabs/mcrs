use mcrs_minecraft_profile::offline_player_uuid;

#[test]
fn offline_player_uuid_matches_vanilla() {
    assert_eq!(
        offline_player_uuid("Notch").to_string(),
        "b50ad385-829d-3141-a216-7e7d7539ba7f"
    );
}
