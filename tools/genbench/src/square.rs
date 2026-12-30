const SLICE: i32 = 16;

pub fn slices(radius: i32) -> Vec<[i32; 4]> {
    let starts = || (-radius..radius).step_by(SLICE as usize);
    let end = |start: i32| (start + SLICE).min(radius);
    starts()
        .flat_map(|x| starts().map(move |z| (x, z)))
        .map(|(x, z)| [x * 16, z * 16, end(x) * 16 - 1, end(z) * 16 - 1])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_tile_the_square_once_when_the_radius_is_not_a_multiple_of_the_slice() {
        let radius = 20;
        let mut seen = std::collections::HashSet::new();
        for [x1, z1, x2, z2] in slices(radius) {
            assert!(x1 % 16 == 0 && z1 % 16 == 0 && (x2 + 1) % 16 == 0 && (z2 + 1) % 16 == 0);
            for cx in (x1 >> 4)..=(x2 >> 4) {
                for cz in (z1 >> 4)..=(z2 >> 4) {
                    assert!(seen.insert((cx, cz)), "chunk {cx} {cz} twice");
                }
            }
        }
        assert_eq!(seen.len() as i32, 4 * radius * radius);
        assert!(
            seen.iter()
                .all(|&(x, z)| (-radius..radius).contains(&x) && (-radius..radius).contains(&z))
        );
    }
}
