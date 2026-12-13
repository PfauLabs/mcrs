use mcrs_minecraft_item_entity::ItemEntity;

#[test]
fn ien_pck_002_only_the_owner_picks_up_and_only_after_the_delay() {
    let (player, other) = (1, 2);
    let cases = [
        (0, None, true),
        (0, Some(player), true),
        (0, Some(other), false),
        (1, None, false),
    ];
    for (delay, owner, picked) in cases {
        assert_eq!(
            ItemEntity::with_pickup_delay(delay).can_be_picked_up_by(owner, player),
            picked,
            "{delay} {owner:?}"
        );
    }
}
