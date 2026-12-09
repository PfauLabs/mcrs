use mcrs_minecraft_volume::Access;

pub const WEAKEST_FIRST: [Access; 5] = [
    Access::Outside,
    Access::Unloaded,
    Access::Foreign,
    Access::Read,
    Access::Write,
];

#[test]
fn meet_keeps_the_weaker_right() {
    for (i, a) in WEAKEST_FIRST.iter().enumerate() {
        for (j, b) in WEAKEST_FIRST.iter().enumerate() {
            assert_eq!(a.meet(*b), WEAKEST_FIRST[i.min(j)], "{a:?} meet {b:?}");
        }
    }
}
