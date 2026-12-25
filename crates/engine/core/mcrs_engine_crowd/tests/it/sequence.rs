use std::collections::{BTreeMap, BTreeSet};

use mcrs_engine_crowd::{Chooser, CrowdGrid, Limits, ShownSet, Viewpoint};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_random::{Random, legacy::LegacyRandom};

use crate::oracle::{Oracle, Outcome};

const OWN: EntityId = EntityId(0);

#[derive(Clone, Copy, Debug)]
enum Step {
    Wander {
        ticks: u32,
        stride: f64,
    },
    Teleport([f64; 3]),
    Join {
        ids: [u64; 2],
        center: [f64; 3],
        spread: f64,
    },
    Leave([u64; 2]),
    Swap,
}

#[derive(Debug)]
struct Case {
    name: &'static str,
    limits: Option<Limits>,
    max_gains: usize,
    reach: u32,
    steps: &'static [Step],
}

const SPAWN: [f64; 3] = [-3.0, 70.0, 5.0];

const EVERYBODY: usize = 2000;

const fn limits(shown: usize, full_rate: usize) -> Option<Limits> {
    Some(Limits { shown, full_rate })
}

const CASES: &[Case] = &[
    Case {
        name: "a crowd that wanders in and out of reach",
        limits: limits(120, 60),
        max_gains: 24,
        reach: 24,
        steps: &[
            Step::Join {
                ids: [0, 900],
                center: SPAWN,
                spread: 40.0,
            },
            Step::Wander {
                ticks: 60,
                stride: 3.0,
            },
        ],
    },
    Case {
        name: "a count that crosses the limits",
        limits: limits(150, 140),
        max_gains: 40,
        reach: 20,
        steps: &[
            Step::Join {
                ids: [0, 200],
                center: SPAWN,
                spread: 22.0,
            },
            Step::Wander {
                ticks: 80,
                stride: 5.0,
            },
        ],
    },
    Case {
        name: "a full rate above the shown limit",
        limits: limits(30, 90),
        max_gains: 10,
        reach: 32,
        steps: &[
            Step::Join {
                ids: [0, 80],
                center: SPAWN,
                spread: 24.0,
            },
            Step::Wander {
                ticks: 6,
                stride: 2.0,
            },
            Step::Join {
                ids: [80, 300],
                center: SPAWN,
                spread: 24.0,
            },
            Step::Wander {
                ticks: 12,
                stride: 2.0,
            },
            Step::Leave([85, 300]),
            Step::Wander {
                ticks: 6,
                stride: 2.0,
            },
        ],
    },
    Case {
        name: "a viewer that teleports away and back",
        limits: limits(100, 40),
        max_gains: 100,
        reach: 48,
        steps: &[
            Step::Join {
                ids: [0, 400],
                center: SPAWN,
                spread: 30.0,
            },
            Step::Wander {
                ticks: 4,
                stride: 1.0,
            },
            Step::Teleport([5000.0, 70.0, -5000.0]),
            Step::Wander {
                ticks: 2,
                stride: 1.0,
            },
            Step::Teleport([30.0, 90.0, 30.0]),
            Step::Wander {
                ticks: 4,
                stride: 1.0,
            },
        ],
    },
    Case {
        name: "a mass join on one spot and a mass leave",
        limits: limits(300, 100),
        max_gains: 64,
        reach: 64,
        steps: &[
            Step::Join {
                ids: [0, 100],
                center: SPAWN,
                spread: 50.0,
            },
            Step::Wander {
                ticks: 4,
                stride: 1.0,
            },
            Step::Join {
                ids: [100, 2000],
                center: SPAWN,
                spread: 0.0,
            },
            Step::Wander {
                ticks: 8,
                stride: 1.0,
            },
            Step::Leave([50, 1900]),
            Step::Wander {
                ticks: 6,
                stride: 1.0,
            },
        ],
    },
    Case {
        name: "everybody in one cell",
        limits: limits(130, 50),
        max_gains: 50,
        reach: 16,
        steps: &[
            Step::Join {
                ids: [0, 1000],
                center: [2.0, 64.0, 2.0],
                spread: 1.5,
            },
            Step::Swap,
            Step::Wander {
                ticks: 8,
                stride: 0.5,
            },
        ],
    },
    Case {
        name: "equal distances",
        limits: limits(110, 50),
        max_gains: 30,
        reach: 16,
        steps: &[
            Step::Join {
                ids: [0, 500],
                center: SPAWN,
                spread: 0.0,
            },
            Step::Wander {
                ticks: 6,
                stride: 0.0,
            },
            Step::Swap,
            Step::Wander {
                ticks: 6,
                stride: 0.0,
            },
        ],
    },
    Case {
        name: "nobody can be shown",
        limits: limits(0, 0),
        max_gains: 10,
        reach: 16,
        steps: &[Step::Join {
            ids: [0, 50],
            center: SPAWN,
            spread: 8.0,
        }],
    },
    Case {
        name: "a crowd without limits",
        limits: None,
        max_gains: EVERYBODY,
        reach: 24,
        steps: &[
            Step::Join {
                ids: [0, 1500],
                center: SPAWN,
                spread: 30.0,
            },
            Step::Wander {
                ticks: 30,
                stride: 3.0,
            },
            Step::Swap,
            Step::Teleport([5000.0, 70.0, -5000.0]),
            Step::Wander {
                ticks: 2,
                stride: 1.0,
            },
            Step::Teleport(SPAWN),
            Step::Leave([100, 700]),
            Step::Wander {
                ticks: 6,
                stride: 3.0,
            },
        ],
    },
];

struct Run<'a> {
    case: &'a Case,
    random: LegacyRandom,
    crowd: BTreeMap<EntityId, [f64; 3]>,
    viewer: [f64; 3],
    own: EntityId,
    grid: CrowdGrid,
    chooser: Chooser,
    shown: ShownSet,
    oracle: Oracle,
}

impl Run<'_> {
    fn shift(&mut self, [x, y, z]: [f64; 3], spread: f64) -> [f64; 3] {
        let mut axis = |value: f64, spread: f64| {
            let shift = (self.random.next_f64() * 2.0 - 1.0) * spread;
            ((value + shift) * 2.0).round() / 2.0
        };
        [axis(x, spread), axis(y, spread / 8.0), axis(z, spread)]
    }

    fn put(&mut self, subject: EntityId, position: [f64; 3]) {
        self.crowd.insert(subject, position);
        self.grid.place(subject, position);
        if subject == self.own {
            self.viewer = position;
        }
    }

    fn step(&mut self, step: Step) {
        match step {
            Step::Wander { ticks, stride } => {
                for _ in 0..ticks {
                    for (subject, position) in self.crowd.clone() {
                        let position = self.shift(position, stride);
                        self.put(subject, position);
                    }
                    self.check(step);
                }
            }
            Step::Teleport(position) => self.put(self.own, position),
            Step::Join {
                ids: [first, end],
                center,
                spread,
            } => {
                for id in first..end {
                    let position = self.shift(center, spread);
                    self.put(EntityId(id), position);
                }
            }
            Step::Leave([first, end]) => {
                for id in (first..end).map(EntityId) {
                    self.crowd.remove(&id);
                    self.grid.remove(id);
                }
                let gone = EntityId(first);
                let was_shown = self.oracle.shown.remove(&gone).is_some();
                assert_eq!(self.shown.remove(gone), was_shown, "{}", self.case.name);
            }
            Step::Swap => self.own = EntityId(1),
        }
        self.check(step);
    }

    fn check(&mut self, step: Step) {
        let Case {
            name,
            limits,
            max_gains,
            reach,
            ..
        } = *self.case;
        let viewpoint = Viewpoint {
            position: self.viewer,
            own: Some(self.own),
            reach,
        };
        match limits {
            Some(limits) => {
                self.chooser
                    .choose(&self.grid, viewpoint, limits, max_gains, &mut self.shown);
            }
            None => (self.chooser).choose_all(&self.grid, viewpoint, &mut self.shown),
        }
        let mut outcome = Outcome {
            shown: self.shown.as_slice().to_vec(),
            dropped: self.chooser.dropped().to_vec(),
            gained: self.chooser.gained().to_vec(),
        };

        let limit = limits.unwrap_or(Limits {
            shown: EVERYBODY,
            full_rate: EVERYBODY,
        });
        assert!(outcome.shown.len() <= limit.shown, "{name}, {step:?}");
        assert!(
            outcome.shown.iter().all(|shown| shown.subject != self.own),
            "{name}, {step:?}"
        );
        if limits.is_some() && outcome.gained.len() < max_gains {
            self.assert_nearest_part_is_shown(viewpoint, limit, &outcome);
        }
        let dropped: BTreeSet<EntityId> = outcome.dropped.iter().copied().collect();
        assert!(
            !(outcome.gained.iter()).any(|gained| dropped.contains(&gained.subject)),
            "{name}, {step:?}"
        );
        let mut expected = self.oracle.choose(&self.crowd, viewpoint, limit, max_gains);
        if limits.is_none() {
            outcome.gained.sort_unstable_by_key(|gained| gained.subject);
            expected
                .gained
                .sort_unstable_by_key(|gained| gained.subject);
        }
        assert_eq!(outcome, expected, "{name}, {step:?}");
    }

    fn assert_nearest_part_is_shown(
        &self,
        viewpoint: Viewpoint,
        limits: Limits,
        outcome: &Outcome,
    ) {
        let [from_x, from_y, from_z] = viewpoint.position;
        let reach = f64::from(viewpoint.reach);
        let mut in_reach: Vec<(f64, EntityId)> = (self.crowd.iter())
            .filter(|&(&subject, _)| subject != self.own)
            .filter_map(|(&subject, &[x, y, z])| {
                let horizontal = (x - from_x).powi(2) + (z - from_z).powi(2);
                let squared = horizontal + (y - from_y).powi(2);
                (horizontal <= reach * reach).then_some((squared, subject))
            })
            .collect();
        in_reach.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, near) in in_reach.iter().take(limits.shown * 2 / 5) {
            assert!(
                outcome.shown.iter().any(|shown| shown.subject == *near),
                "{}: {near:?} is near",
                self.case.name
            );
        }
    }
}

#[test]
fn a_full_set_does_not_change_while_the_players_step_to_and_fro() {
    const LIMITS: Limits = Limits {
        shown: 200,
        full_rate: 128,
    };
    let mut random = LegacyRandom::new(1);
    let mut within = |spread: f64| (random.next_f64() * 2.0 - 1.0) * spread;
    let homes: Vec<[f64; 2]> = (0..2000).map(|_| [within(40.0), within(40.0)]).collect();
    let viewpoint = Viewpoint {
        position: [0.0, 64.0, 0.0],
        own: None,
        reach: 128,
    };
    let mut grid = CrowdGrid::default();
    let mut chooser = Chooser::default();
    let mut shown = ShownSet::default();
    for round in 0..100 {
        for (id, [x, z]) in (0..).zip(&homes) {
            grid.place(EntityId(id), [x + within(1.5), 64.0, z + within(1.5)]);
        }
        chooser.choose(&grid, viewpoint, LIMITS, LIMITS.shown, &mut shown);
        assert_eq!(shown.as_slice().len(), LIMITS.shown);
        if round > 0 {
            assert_eq!(chooser.gained(), [], "round {round}");
            assert_eq!(chooser.dropped(), [], "round {round}");
        }
    }
}

#[test]
fn each_step_of_a_crowd_gives_what_a_full_sort_gives() {
    for case in CASES {
        for seed in 0..3 {
            let mut run = Run {
                case,
                random: LegacyRandom::new(seed),
                crowd: BTreeMap::new(),
                viewer: SPAWN,
                own: OWN,
                grid: CrowdGrid::default(),
                chooser: Chooser::default(),
                shown: ShownSet::default(),
                oracle: Oracle::default(),
            };
            for &step in case.steps {
                run.step(step);
            }
        }
    }
}
