use mcrs_minecraft_inventory_player::PickPlan;
use mcrs_minecraft_inventory_player::PlayerMode;
use mcrs_minecraft_inventory_player::PlayerMode::{Creative, NotCreative};
use mcrs_minecraft_inventory_player::Probe;
use mcrs_minecraft_inventory_player::Probe::{Empty, Enchanted, Match, Plain};
use mcrs_minecraft_inventory_player::plan_pick;

fn inventory(fill: Probe, set: &[(usize, Probe)]) -> [Probe; 36] {
    let mut slots = [fill; 36];
    for &(index, probe) in set {
        if let Some(slot) = slots.get_mut(index) {
            *slot = probe;
        }
    }
    slots
}

fn run(selected: u8, mode: PlayerMode, slots: &[Probe; 36]) -> PickPlan {
    plan_pick(selected, mode, |slot| {
        slots.get(usize::from(slot)).copied().unwrap_or(Empty)
    })
}

fn hotbar_of(fill: Probe, set: &[(usize, Probe)]) -> [Probe; 36] {
    let mut slots = inventory(Empty, set);
    for slot in slots.iter_mut().take(9) {
        *slot = fill;
    }
    for &(index, probe) in set {
        if let Some(slot) = slots.get_mut(index) {
            *slot = probe;
        }
    }
    slots
}

#[test]
fn pck_inv_001_to_003_the_plan_of_a_survival_pick() {
    let cases = [
        (
            "s-hotbar-match",
            0,
            NotCreative,
            inventory(Empty, &[(4, Match)]),
            PickPlan::Select(4),
        ),
        (
            "s-main-match",
            2,
            NotCreative,
            inventory(Empty, &[(2, Plain), (3, Plain), (11, Match)]),
            PickPlan::Swap {
                hotbar: 4,
                from: 11,
            },
        ),
        (
            "s-main-match-wrap",
            7,
            NotCreative,
            hotbar_of(Plain, &[(0, Empty), (9, Match)]),
            PickPlan::Swap { hotbar: 0, from: 9 },
        ),
        (
            "s-main-match-skip-enchanted",
            3,
            NotCreative,
            hotbar_of(Plain, &[(3, Enchanted), (4, Enchanted), (15, Match)]),
            PickPlan::Swap {
                hotbar: 5,
                from: 15,
            },
        ),
        (
            "s-main-match-all-enchanted",
            6,
            NotCreative,
            hotbar_of(Enchanted, &[(30, Match)]),
            PickPlan::Swap {
                hotbar: 6,
                from: 30,
            },
        ),
        (
            "s-no-match",
            0,
            NotCreative,
            inventory(Empty, &[(0, Plain)]),
            PickPlan::Stay,
        ),
    ];
    for (name, selected, mode, slots, expected) in cases {
        assert_eq!(run(selected, mode, &slots), expected, "{name}");
    }
}

#[test]
fn pck_inv_004_the_plan_of_a_creative_pick() {
    let cases = [
        (
            "c-empty",
            0,
            Creative,
            inventory(Empty, &[]),
            PickPlan::Create {
                hotbar: 0,
                displaced: None,
            },
        ),
        (
            "c-next-empty",
            0,
            Creative,
            inventory(Empty, &[(0, Plain)]),
            PickPlan::Create {
                hotbar: 1,
                displaced: None,
            },
        ),
        (
            "c-hotbar-full",
            4,
            Creative,
            hotbar_of(Plain, &[]),
            PickPlan::Create {
                hotbar: 4,
                displaced: Some(9),
            },
        ),
        (
            "c-hotbar-full-enchanted",
            4,
            Creative,
            hotbar_of(Enchanted, &[(5, Plain)]),
            PickPlan::Create {
                hotbar: 5,
                displaced: Some(9),
            },
        ),
        (
            "c-all-full",
            2,
            Creative,
            inventory(Plain, &[]),
            PickPlan::Create {
                hotbar: 2,
                displaced: None,
            },
        ),
        (
            "c-main-match",
            2,
            Creative,
            inventory(Empty, &[(2, Plain), (3, Plain), (11, Match)]),
            PickPlan::Swap {
                hotbar: 4,
                from: 11,
            },
        ),
    ];
    for (name, selected, mode, slots, expected) in cases {
        assert_eq!(run(selected, mode, &slots), expected, "{name}");
    }
}
