//! The level list.

use crate::machine::{CargoKind, Kind, Level, Part, Wall};

const fn wall(x: f32, y: f32, w: f32, h: f32) -> Wall {
    Wall { x, y, w, h }
}

pub static LEVELS: [Level; 10] = [
    Level {
        name: "First Drop",
        hint: "Drag a plank under the present, turn it into a ramp, then press GO. Ring the bell on the way for a star.",
        walls: &[],
        fixed: &[],
        cargo: &[(CargoKind::Present, 1.5, 7.5)],
        sack: (5.0, 0.0),
        bells: &[(3.5, 3.0)],
        tray: &[(Kind::Plank, 2)],
        par: 1,
        solution: &[Part::new(Kind::Plank, 2.0, 4.0).rot(22)],
    },
    Level {
        name: "Trampoline Park",
        hint: "Trampolines throw things back up. Tilt one to send the present over the wall.",
        walls: &[wall(3.5, 0.0, 0.5, 4.0)],
        fixed: &[],
        cargo: &[(CargoKind::Present, 1.0, 7.5)],
        sack: (6.5, 0.0),
        bells: &[(3.75, 5.5)],
        tray: &[(Kind::Trampoline, 2), (Kind::Plank, 1), (Kind::Peg, 1)],
        par: 1,
        solution: &[Part::new(Kind::Trampoline, 0.75, 5.25).rot(22)],
    },
    Level {
        name: "Snow Day",
        hint: "The present is stuck on a shelf. Snowballs fall when you press GO: aim one at it.",
        walls: &[wall(0.0, 5.0, 2.5, 0.3)],
        fixed: &[],
        cargo: &[(CargoKind::Present, 1.0, 5.55)],
        sack: (5.5, 0.0),
        bells: &[(3.0, 4.0)],
        tray: &[(Kind::Snowball, 1), (Kind::Plank, 2)],
        par: 2,
        solution: &[
            Part::new(Kind::Snowball, 0.5, 7.75),
            Part::new(Kind::Plank, 2.75, 3.75).rot(22),
        ],
    },
    Level {
        name: "Nutcracker Suite",
        hint: "The snowball is too big for the doorway, but a row of toppling nutcrackers can pass its push along.",
        walls: &[
            wall(0.0, 2.7, 2.5, 0.8),
            wall(2.5, 2.7, 3.5, 0.3),
            wall(2.6, 4.0, 3.5, 0.3),
        ],
        fixed: &[
            Part::new(Kind::Plank, 1.0, 3.85).rot(23),
            Part::new(Kind::Snowball, 0.5, 4.4),
            Part::new(Kind::Nutcracker, 2.75, 3.45),
        ],
        cargo: &[(CargoKind::Present, 5.8, 3.25)],
        sack: (6.9, 0.0),
        bells: &[(6.4, 2.25)],
        tray: &[(Kind::Nutcracker, 4)],
        par: 3,
        solution: &[
            Part::new(Kind::Nutcracker, 3.5, 3.5),
            Part::new(Kind::Nutcracker, 4.0, 3.5),
            Part::new(Kind::Nutcracker, 5.0, 3.5),
        ],
    },
    Level {
        name: "Parcel Post",
        hint: "Square parcels will not roll. Conveyors carry them; flip one to reverse its belt.",
        walls: &[wall(4.1, 0.0, 0.4, 2.5)],
        fixed: &[],
        cargo: &[(CargoKind::Parcel, 7.0, 6.5)],
        sack: (1.25, 0.0),
        bells: &[(3.0, 4.5)],
        tray: &[(Kind::Conveyor, 2), (Kind::Plank, 1)],
        par: 2,
        solution: &[
            Part::new(Kind::Conveyor, 6.5, 5.5).flipped(),
            Part::new(Kind::Conveyor, 4.5, 4.5).flipped(),
        ],
    },
    Level {
        name: "Fling",
        hint: "Drop something heavy on the high end of the seesaw. The higher the drop, the bigger the fling.",
        walls: &[wall(3.4, 0.0, 0.35, 1.75)],
        fixed: &[Part::new(Kind::Seesaw, 5.75, 0.5)],
        cargo: &[(CargoKind::Present, 6.5, 0.6)],
        sack: (0.65, 0.0),
        bells: &[(3.0, 3.5)],
        tray: &[
            (Kind::Snowball, 1),
            (Kind::Crate, 1),
            (Kind::Plank, 1),
            (Kind::Trampoline, 1),
        ],
        par: 1,
        solution: &[Part::new(Kind::Snowball, 5.25, 5.75)],
    },
    Level {
        name: "Pop Goes the Present",
        hint: "A jack-in-the-box punches whatever lands on its lid. Turn it to aim.",
        walls: &[wall(5.5, 0.0, 2.5, 4.5)],
        fixed: &[],
        cargo: &[(CargoKind::Present, 1.0, 7.5)],
        sack: (7.35, 4.5),
        bells: &[(4.0, 7.0)],
        tray: &[(Kind::JackBox, 2), (Kind::Plank, 1), (Kind::Peg, 1)],
        par: 1,
        solution: &[Part::new(Kind::JackBox, 0.5, 5.0).rot(21)],
    },
    Level {
        name: "Handle With Care",
        hint: "Glass baubles shatter on hard landings. Trampolines and the sack are soft. A fan gets it moving.",
        walls: &[wall(0.0, 6.0, 2.0, 0.3)],
        fixed: &[],
        cargo: &[(CargoKind::Bauble, 1.25, 6.52)],
        sack: (6.5, 0.0),
        bells: &[(6.0, 7.75)],
        tray: &[(Kind::Fan, 1), (Kind::Trampoline, 2), (Kind::Plank, 2)],
        par: 2,
        solution: &[
            Part::new(Kind::Fan, 0.75, 6.75).rot(23),
            Part::new(Kind::Trampoline, 4.25, 5.5).rot(1),
        ],
    },
    Level {
        name: "Up, Up and Away",
        hint: "Balloons rise when you press GO. Planks overhead steer them, just like ramps upside down.",
        walls: &[wall(3.85, 5.0, 0.3, 0.5)],
        fixed: &[Part::new(Kind::Plank, 5.5, 5.9).rot(22)],
        cargo: &[(CargoKind::Present, 4.0, 5.75)],
        sack: (0.65, 0.0),
        bells: &[(1.75, 2.75)],
        tray: &[(Kind::Balloon, 2), (Kind::Plank, 2)],
        par: 2,
        solution: &[
            Part::new(Kind::Balloon, 5.0, 2.25),
            Part::new(Kind::Plank, 3.5, 3.75).rot(2),
        ],
    },
    Level {
        name: "The Night Before",
        hint: "Two deliveries, one sack, the whole toy box. There are lots of ways to do it.",
        walls: &[wall(0.0, 2.2, 2.0, 0.3), wall(3.25, 2.0, 1.5, 0.3)],
        fixed: &[],
        cargo: &[(CargoKind::Present, 1.0, 2.75), (CargoKind::Parcel, 7.0, 6.5)],
        sack: (4.0, 0.0),
        bells: &[(0.5, 5.5), (5.0, 1.6)],
        tray: &[
            (Kind::Snowball, 2),
            (Kind::Plank, 2),
            (Kind::Conveyor, 1),
            (Kind::Fan, 1),
            (Kind::Trampoline, 1),
            (Kind::JackBox, 1),
            (Kind::Seesaw, 1),
            (Kind::Crate, 1),
        ],
        par: 3,
        solution: &[
            Part::new(Kind::Snowball, 0.5, 8.5),
            Part::new(Kind::Plank, 2.25, 1.25).rot(23),
            Part::new(Kind::Conveyor, 6.75, 2.0).rot(2).flipped(),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{BOARD_H, BOARD_W, Machine, Outcome, SACK_HEIGHT, SACK_INNER_HALF, SNAP, stars};
    use glam::Vec2;

    /// A small fixed-seed xorshift, so the jiggle test is the same on every run.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) % n
        }
    }

    fn clean(machine: &Machine) -> bool {
        machine.conflicts().iter().all(|c| !c)
    }

    #[test]
    fn stored_solutions_earn_three_stars() {
        for level in &LEVELS {
            assert!(!level.solution.is_empty(), "{}: no stored solution", level.name);
            assert_eq!(
                level.solution.len(),
                level.par as usize,
                "{}: par is the stored solution's size",
                level.name
            );
            for (kind, stock) in level.tray {
                let used = level.solution.iter().filter(|p| p.kind == *kind).count();
                assert!(
                    used <= *stock as usize,
                    "{}: uses {used} of {kind:?}, tray has {stock}",
                    level.name
                );
            }
            for part in level.solution {
                assert!(
                    level.tray.iter().any(|(k, _)| *k == part.kind),
                    "{}: {:?} is not in the tray",
                    level.name,
                    part.kind
                );
                assert_eq!(
                    *part,
                    part.snapped(),
                    "{}: {part:?} is off the placement grid",
                    level.name
                );
                assert!(
                    part.kind.rotatable() || part.rot == 0,
                    "{}: {:?} cannot be turned",
                    level.name,
                    part.kind
                );
                assert!(
                    part.kind.flippable() || !part.flip,
                    "{}: {:?} cannot be flipped",
                    level.name,
                    part.kind
                );
            }
            let mut machine = Machine::new(level, level.solution);
            assert!(clean(&machine), "{}: stored solution has overlapping parts", level.name);
            assert_eq!(
                machine.run_to_end(),
                Outcome::Won,
                "{}: stored solution does not deliver",
                level.name
            );
            assert_eq!(
                stars(level, &machine),
                3,
                "{}: stored solution misses a star",
                level.name
            );
            assert!(
                machine.time < 10.0,
                "{}: stored solution takes {:.1}s",
                level.name,
                machine.time
            );
        }
    }

    #[test]
    fn no_level_solves_itself() {
        for level in &LEVELS {
            let mut machine = Machine::new(level, &[]);
            assert!(clean(&machine), "{}: the level's own parts overlap", level.name);
            assert_ne!(
                machine.run_to_end(),
                Outcome::Won,
                "{}: wins with an empty board",
                level.name
            );
        }
    }

    /// Nudge every part of the stored solution a notch in a random direction, sixteen times
    /// over; most of those must still deliver, or the solution is too finicky to show anyone.
    #[test]
    fn stored_solutions_survive_a_jiggle() {
        for (n, level) in LEVELS.iter().enumerate() {
            let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ n as u64);
            let (mut legal, mut wins, mut tries) = (0, 0, 0);
            while legal < 16 {
                tries += 1;
                assert!(
                    tries < 5000,
                    "{}: hardly any jiggle of the stored solution is legal",
                    level.name
                );
                let jiggled: Vec<Part> = level
                    .solution
                    .iter()
                    .map(|p| {
                        let mut q = *p;
                        q.pos += Vec2::new(rng.below(3) as f32 - 1.0, rng.below(3) as f32 - 1.0) * SNAP;
                        q.snapped()
                    })
                    .collect();
                let mut machine = Machine::new(level, &jiggled);
                if !clean(&machine) {
                    continue;
                }
                legal += 1;
                wins += (machine.run_to_end() == Outcome::Won) as u32;
            }
            assert!(wins >= 8, "{}: only {wins} of 16 jiggled solutions deliver", level.name);
        }
    }

    #[test]
    fn names_and_hints() {
        for (i, level) in LEVELS.iter().enumerate() {
            assert!(
                !level.name.is_empty() && !level.hint.is_empty(),
                "level {} needs a name and a hint",
                i + 1
            );
            assert!(
                LEVELS[..i].iter().all(|other| other.name != level.name),
                "two levels are called {}",
                level.name
            );
            assert!(
                !level.tray.is_empty() && level.par > 0,
                "{}: empty tray or zero par",
                level.name
            );
        }
    }

    #[test]
    fn everything_starts_on_the_board() {
        let inside =
            |x: f32, y: f32, margin: f32| x >= margin && x <= BOARD_W - margin && y >= margin && y <= BOARD_H - margin;
        for level in &LEVELS {
            assert!(!level.cargo.is_empty(), "{}: nothing to deliver", level.name);
            for (kind, x, y) in level.cargo {
                assert!(
                    inside(*x, *y, 0.25),
                    "{}: {} starts off the board",
                    level.name,
                    kind.name()
                );
            }
            for (x, y) in level.bells {
                assert!(inside(*x, *y, 0.2), "{}: bell off the board", level.name);
            }
            let (x, y) = level.sack;
            // The cloth is 0.1 thick outside the pocket.
            let half = SACK_INNER_HALF + 0.1 - 1e-4;
            assert!(
                x - half >= 0.0 && x + half <= BOARD_W,
                "{}: sack off the board",
                level.name
            );
            assert!(
                y >= 0.0 && y + SACK_HEIGHT <= BOARD_H,
                "{}: sack off the board",
                level.name
            );
            for w in level.walls {
                assert!(
                    w.x >= 0.0 && w.y >= 0.0 && w.x + w.w <= BOARD_W && w.y + w.h <= BOARD_H,
                    "{}: wall off the board",
                    level.name
                );
            }
        }
    }
}
