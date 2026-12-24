//! The four houses on Santa's route: who is (almost) asleep in each, and where.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatcherKind {
    /// Sleeps deeply, telegraphs generously, but hears jingling bells.
    Dog,
    /// Light sleeper: quick glances, short warnings, and the occasional double-take.
    Cat,
    /// Up past bedtime on the landing, sweeping the floor with a flashlight.
    Kid,
}

#[derive(Clone, Copy, Debug)]
pub struct WatcherSpec {
    pub kind: WatcherKind,
    /// Where the creature sits along the room.
    pub x: f32,
    /// Stretch of floor it can see once it is looking.
    pub zone: (f32, f32),
    /// Dog/Cat: how long it dozes between looks (min, max seconds).
    pub sleep: (f32, f32),
    /// Dog/Cat: warning time between the first twitch and the look.
    pub telegraph: f32,
    /// Dog/Cat: how long it stares (min, max seconds).
    pub look: (f32, f32),
    /// Cat: chance of a quick double-take right after looking away.
    pub fakeout: f32,
    /// Kid: seconds for one full there-and-back sweep of the flashlight.
    pub sweep_period: f32,
    /// Kid: half-width of the pool of light on the floor.
    pub beam_half: f32,
    /// Kid: starting phase of the sweep (radians).
    pub phase: f32,
    /// Dog/Cat: fixed length of the very first doze (0 = random like the rest). Lets the first
    /// house stage its lesson: the dog always stirs just as Santa first tiptoes past.
    pub first_sleep: f32,
}

impl WatcherSpec {
    pub fn zone_mid(&self) -> f32 {
        (self.zone.0 + self.zone.1) * 0.5
    }

    const fn first(mut self, first_sleep: f32) -> Self {
        self.first_sleep = first_sleep;
        self
    }
}

const fn dog(x: f32, zone: (f32, f32), sleep: (f32, f32), telegraph: f32, look: (f32, f32)) -> WatcherSpec {
    WatcherSpec {
        kind: WatcherKind::Dog,
        x,
        zone,
        sleep,
        telegraph,
        look,
        fakeout: 0.0,
        sweep_period: 0.0,
        beam_half: 0.0,
        phase: 0.0,
        first_sleep: 0.0,
    }
}

const fn cat(
    x: f32,
    zone: (f32, f32),
    sleep: (f32, f32),
    telegraph: f32,
    look: (f32, f32),
    fakeout: f32,
) -> WatcherSpec {
    WatcherSpec {
        kind: WatcherKind::Cat,
        x,
        zone,
        sleep,
        telegraph,
        look,
        fakeout,
        sweep_period: 0.0,
        beam_half: 0.0,
        phase: 0.0,
        first_sleep: 0.0,
    }
}

const fn kid(zone: (f32, f32), sweep_period: f32, phase: f32) -> WatcherSpec {
    WatcherSpec {
        kind: WatcherKind::Kid,
        x: (zone.0 + zone.1) * 0.5,
        zone,
        sleep: (0.0, 0.0),
        telegraph: 0.0,
        look: (0.0, 0.0),
        fakeout: 0.0,
        sweep_period,
        beam_half: 0.95,
        phase,
        first_sleep: 0.0,
    }
}

#[derive(Clone, Debug)]
pub struct LevelSpec {
    pub goal_x: f32,
    /// Seconds until sunrise.
    pub time_limit: f32,
    pub watchers: Vec<WatcherSpec>,
    /// Hiding places between the watched stretches; Santa restarts from the last one he passed.
    pub safe_spots: Vec<f32>,
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelId {
    Cottage = 0,
    Townhouse = 1,
    Manor = 2,
    GrandLodge = 3,
}

impl LevelId {
    pub const ALL: [LevelId; 4] = [
        LevelId::Cottage,
        LevelId::Townhouse,
        LevelId::Manor,
        LevelId::GrandLodge,
    ];

    pub fn name(self) -> &'static str {
        match self {
            LevelId::Cottage => "Cozy Cottage",
            LevelId::Townhouse => "Townhouse",
            LevelId::Manor => "Mistletoe Manor",
            LevelId::GrandLodge => "Grand Lodge",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            LevelId::Cottage => "One sleepy dog and a drowsy cat",
            LevelId::Townhouse => "A flashlight on the landing, and a cat that looks twice",
            LevelId::Manor => "Overlapping watchers and a long, long hallway",
            LevelId::GrandLodge => "Everyone is nearly awake",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            LevelId::Cottage => "silent_night_best_cottage",
            LevelId::Townhouse => "silent_night_best_townhouse",
            LevelId::Manor => "silent_night_best_manor",
            LevelId::GrandLodge => "silent_night_best_lodge",
        }
    }

    pub fn next(self) -> LevelId {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn spec(self) -> LevelSpec {
        match self {
            LevelId::Cottage => LevelSpec {
                goal_x: 19.0,
                time_limit: 34.0,
                watchers: vec![
                    dog(7.5, (4.5, 10.5), (1.8, 2.6), 1.0, (1.3, 1.7)).first(3.1),
                    cat(14.5, (12.5, 16.5), (1.5, 2.3), 0.65, (0.9, 1.3), 0.0),
                ],
                safe_spots: vec![0.0, 11.5, 17.5],
                seed: 0xC077_A6E1,
            },
            LevelId::Townhouse => LevelSpec {
                goal_x: 26.0,
                time_limit: 50.0,
                watchers: vec![
                    kid((3.5, 10.0), 6.6, 4.1),
                    dog(14.0, (11.5, 17.0), (1.6, 2.6), 0.85, (1.3, 1.9)),
                    cat(21.5, (19.0, 24.0), (1.4, 2.3), 0.6, (0.8, 1.2), 0.35),
                ],
                safe_spots: vec![0.0, 10.75, 18.0, 25.0],
                seed: 0x70BB_0052,
            },
            LevelId::Manor => LevelSpec {
                goal_x: 33.0,
                time_limit: 95.0,
                watchers: vec![
                    cat(5.5, (3.0, 8.0), (1.4, 2.3), 0.65, (0.8, 1.2), 0.4),
                    kid((9.5, 18.0), 7.6, 1.2),
                    dog(14.0, (11.5, 16.5), (2.0, 3.0), 0.85, (1.2, 1.7)),
                    dog(22.0, (19.5, 24.5), (1.3, 2.0), 0.75, (1.2, 1.7)),
                    kid((25.5, 31.5), 6.0, 0.4),
                    cat(30.3, (27.0, 31.0), (1.8, 2.8), 0.6, (0.8, 1.2), 0.3),
                ],
                safe_spots: vec![0.0, 8.75, 18.75, 25.0, 32.25],
                seed: 0x3A30_0153,
            },
            LevelId::GrandLodge => LevelSpec {
                goal_x: 40.0,
                time_limit: 130.0,
                watchers: vec![
                    kid((3.0, 9.5), 5.6, 0.0),
                    dog(12.5, (10.5, 15.0), (1.5, 2.4), 0.8, (1.2, 1.7)),
                    cat(16.0, (14.0, 18.0), (1.5, 2.5), 0.55, (0.8, 1.2), 0.4),
                    kid((19.5, 27.0), 7.0, 0.0),
                    dog(21.75, (20.0, 23.5), (2.2, 3.2), 0.8, (1.1, 1.5)),
                    cat(25.0, (23.5, 26.5), (1.8, 2.8), 0.55, (0.8, 1.1), 0.3),
                    cat(30.25, (28.0, 32.5), (1.1, 1.9), 0.45, (0.7, 1.1), 0.6),
                    kid((33.5, 39.0), 5.6, 2.0),
                    dog(36.0, (34.0, 38.5), (1.6, 2.6), 0.7, (1.2, 1.8)),
                ],
                safe_spots: vec![0.0, 10.0, 18.75, 27.5, 33.0, 39.5],
                seed: 0x6A4D_10D6,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_places_are_never_watched() {
        for id in LevelId::ALL {
            let spec = id.spec();
            assert_eq!(spec.safe_spots[0], 0.0, "{id:?} must start in the hearth");
            for &s in &spec.safe_spots {
                for w in &spec.watchers {
                    assert!(
                        s <= w.zone.0 - 0.2 || s >= w.zone.1 + 0.2,
                        "{id:?}: hiding place {s} sits inside {:?} zone {:?}",
                        w.kind,
                        w.zone
                    );
                }
            }
        }
    }

    #[test]
    fn zones_fit_inside_the_room() {
        for id in LevelId::ALL {
            let spec = id.spec();
            for w in &spec.watchers {
                assert!(w.zone.0 >= 2.5, "{id:?}: no watcher may cover the hearth");
                assert!(w.zone.1 < spec.goal_x, "{id:?}: the tree itself must be safe");
                assert!(w.zone.1 - w.zone.0 >= 3.0);
                if w.kind == WatcherKind::Kid {
                    assert!(w.zone.1 - w.zone.0 > 4.0 * w.beam_half);
                } else {
                    assert!(w.telegraph >= 0.45, "{id:?}: telegraphs must stay humanly readable");
                    assert!(w.x > w.zone.0 && w.x < w.zone.1);
                }
            }
        }
    }
}
