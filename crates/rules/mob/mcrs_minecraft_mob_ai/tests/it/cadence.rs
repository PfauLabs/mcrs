use mcrs_minecraft_mob_ai::Cadence;

#[test]
fn full_evaluations_start_at_the_first_step_and_follow_the_phase() {
    let even = Cadence::new(100, 0);
    let evaluations: Vec<u64> = (99..108)
        .filter(|tick| even.is_full_evaluation(*tick))
        .collect();
    assert_eq!(
        evaluations,
        [100, 101, 103, 105, 107],
        "tick counts 1, 2, 4, 6, 8"
    );
    let odd = Cadence::new(100, 1);
    let evaluations: Vec<u64> = (99..108)
        .filter(|tick| odd.is_full_evaluation(*tick))
        .collect();
    assert_eq!(evaluations, [100, 102, 104, 106], "tick counts 1, 3, 5, 7");
    assert_eq!(odd.nth_evaluation(100, 3), 104);
    assert_eq!(odd.nth_evaluation(101, 1), 102);
    assert_eq!(even.nth_evaluation(100, 4), 105);
}
