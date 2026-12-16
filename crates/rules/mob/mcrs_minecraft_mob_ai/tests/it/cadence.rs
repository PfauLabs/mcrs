use mcrs_minecraft_mob_ai::is_full_evaluation;

#[test]
fn full_evaluations_start_at_the_first_tick_and_follow_the_phase() {
    let evaluations = |phase| -> Vec<u64> {
        (1..9)
            .filter(|count| is_full_evaluation(*count, phase))
            .collect()
    };
    assert_eq!(evaluations(0), [1, 2, 4, 6, 8], "even phase");
    assert_eq!(evaluations(1), [1, 3, 5, 7], "odd phase");
    assert_eq!(
        evaluations(2),
        evaluations(0),
        "only the parity of the phase counts"
    );
}
