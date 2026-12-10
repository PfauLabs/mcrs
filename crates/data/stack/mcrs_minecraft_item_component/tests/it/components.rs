use mcrs_minecraft_item_component::RepairCost;

#[test]
fn constructors_accept_only_the_ranges_of_the_saved_form() {
    let cases: [(&str, bool, bool); 3] = [
        ("repair cost -1", RepairCost::new(-1).is_some(), false),
        ("repair cost 0", RepairCost::new(0).is_some(), true),
        ("repair cost max", RepairCost::new(i32::MAX).is_some(), true),
    ];
    for (name, accepted, expected) in cases {
        assert_eq!(accepted, expected, "{name}");
    }
}
