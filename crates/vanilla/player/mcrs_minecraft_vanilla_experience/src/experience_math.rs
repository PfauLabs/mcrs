use mcrs_minecraft_engine_player_state::PlayerFileState;

pub(crate) const VALUE_TIERS: [i32; 11] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1];

#[must_use]
pub(crate) const fn need(level: i32) -> i32 {
    if level >= 30 {
        level.saturating_mul(9).saturating_sub(158)
    } else if level >= 15 {
        level.saturating_mul(5).saturating_sub(38)
    } else if level >= 0 {
        level.saturating_mul(2).saturating_add(7)
    } else {
        7
    }
}

pub(crate) fn add_points(state: &mut PlayerFileState, amount: i32) {
    state.score = state.score.wrapping_add(amount);
    state.xp_progress += amount as f32 / need(state.xp_level) as f32;
    state.xp_total =
        (i64::from(state.xp_total) + i64::from(amount)).clamp(0, i64::from(i32::MAX)) as i32;
    while state.xp_progress < 0.0 {
        let remainder = state.xp_progress * need(state.xp_level) as f32;
        let previous_level = state.xp_level;
        add_levels(state, -1);
        if previous_level > 0 {
            state.xp_progress = 1.0 + remainder / need(state.xp_level) as f32;
        } else {
            state.xp_progress = 0.0;
        }
    }
    while state.xp_progress >= 1.0 {
        state.xp_progress = (state.xp_progress - 1.0) * need(state.xp_level) as f32;
        add_levels(state, 1);
        state.xp_progress /= need(state.xp_level) as f32;
    }
}

pub(crate) fn add_levels(state: &mut PlayerFileState, levels: i32) {
    state.xp_level = state.xp_level.saturating_add(levels);
    if state.xp_level < 0 {
        state.xp_level = 0;
        state.xp_progress = 0.0;
        state.xp_total = 0;
    }
}

#[must_use]
pub(crate) const fn player_death_reward(level: i32) -> i32 {
    if level <= 0 {
        return 0;
    }
    let scaled = level.saturating_mul(7);
    if scaled > 100 { 100 } else { scaled }
}

pub(crate) fn split_value_into(mut amount: i32, out: &mut Vec<i32>) {
    out.clear();
    while amount > 0 {
        let Some(&tier) = VALUE_TIERS.iter().find(|&&tier| tier <= amount) else {
            break;
        };
        out.push(tier);
        amount -= tier;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn need_matches_vanilla_level_curve() {
        for (level, expected) in [
            (-5, 7),
            (0, 7),
            (1, 9),
            (14, 35),
            (15, 37),
            (29, 107),
            (30, 112),
            (40, 202),
        ] {
            assert_eq!(need(level), expected, "level {level}");
        }
    }

    #[test]
    fn add_points_crosses_levels_both_ways_and_clamps_total() {
        let mut state = PlayerFileState::default();
        add_points(&mut state, 7);
        assert_eq!(
            (
                state.xp_level,
                state.xp_progress,
                state.xp_total,
                state.score
            ),
            (1, 0.0, 7, 7)
        );

        add_points(&mut state, 0);
        assert_eq!(
            (
                state.xp_level,
                state.xp_progress,
                state.xp_total,
                state.score
            ),
            (1, 0.0, 7, 7)
        );

        add_points(&mut state, -100);
        assert_eq!(
            (state.xp_level, state.xp_progress, state.xp_total),
            (0, 0.0, 0)
        );

        let mut high = PlayerFileState {
            xp_level: 1,
            xp_total: 7,
            xp_progress: 0.0,
            ..PlayerFileState::default()
        };
        add_points(&mut high, -1);
        assert_eq!(high.xp_level, 0);
        assert_eq!(high.xp_total, 6);
        assert!((high.xp_progress - 6.0 / 7.0).abs() < 1.0e-6);

        let mut capped = PlayerFileState {
            xp_total: i32::MAX - 2,
            ..PlayerFileState::default()
        };
        add_points(&mut capped, 10);
        assert_eq!(capped.xp_total, i32::MAX);
    }

    #[test]
    fn split_value_and_player_death_reward_follow_tiers() {
        let mut parts = Vec::new();
        for (amount, expected) in [
            (0, vec![]),
            (1, vec![1]),
            (5, vec![3, 1, 1]),
            (10, vec![7, 3]),
            (100, vec![73, 17, 7, 3]),
            (2500, vec![2477, 17, 3, 3]),
        ] {
            split_value_into(amount, &mut parts);
            assert_eq!(parts, expected, "amount {amount}");
        }
        for (level, expected) in [(0, 0), (-1, 0), (10, 70), (14, 98), (15, 100), (50, 100)] {
            assert_eq!(player_death_reward(level), expected, "level {level}");
        }
    }
}
