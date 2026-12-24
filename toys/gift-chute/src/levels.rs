//! The level list. Boards are drawn as ASCII art (see `Board::parse` for the glyphs).

use crate::sim::{Board, Cargo, Dir, Piece};

const R: Piece = Piece::Ramp(Dir::Right);
const L: Piece = Piece::Ramp(Dir::Left);
const S: Piece = Piece::Shelf;
const BR: Piece = Piece::Booster(Dir::Right);
#[allow(dead_code)]
const BL: Piece = Piece::Booster(Dir::Left);
const SP: Piece = Piece::Spring;

#[derive(Debug)]
pub struct Level {
    pub name: &'static str,
    /// Shown while building: what this level is teaching.
    pub hint: &'static str,
    pub rows: &'static [&'static str],
    pub tray: &'static [(Piece, u8)],
    pub cargo: Cargo,
    /// Pieces allowed for the third star: the fewest that deliver with every bell.
    pub par: u8,
    /// A par solution, for demos and hints.
    pub solution: &'static [(i32, i32, Piece)],
}

impl Level {
    pub fn board(&self) -> Board {
        Board::parse(self.rows)
    }

    pub fn storage_key(&self) -> String {
        format!("gift-chute.stars.{}", self.name.to_lowercase().replace(' ', "-"))
    }
}

pub static LEVELS: [Level; 8] = [
    Level {
        name: "First Drop",
        hint: "Pick the ramp, then tap a square under the hopper. A longer drop flies further.",
        rows: &[
            "H......",
            ".......",
            ".**....",
            ".......",
            ".......",
            ".......",
            ".......",
            "...G...",
        ],
        tray: &[(R, 1)],
        cargo: Cargo::Present,
        par: 1,
        solution: &[(0, 5, R)],
    },
    Level {
        name: "Mind the Gap",
        hint: "Shelves keep the gift rolling. Each point of speed carries it over one gap.",
        rows: &[
            "H......",
            "\\.*.*.G",
            "......#",
            "......#",
            "......#",
            "......#",
            "......#",
            "......#",
        ],
        tray: &[(S, 3)],
        cargo: Cargo::Present,
        par: 2,
        solution: &[(2, 6, S), (4, 6, S)],
    },
    Level {
        name: "Switchback",
        hint: "A ramp facing the other way sends the gift back where it came from.",
        rows: &[
            "..H....",
            ".......",
            ".......",
            "####...",
            ".....*.",
            ".......",
            "...*...",
            "G......",
        ],
        tray: &[(R, 1), (L, 1), (S, 2)],
        cargo: Cargo::Present,
        par: 3,
        solution: &[(2, 6, R), (3, 6, S), (5, 1, L)],
    },
    Level {
        name: "Up and Over",
        hint: "Climbing a ramp costs one speed. Build up enough before the hill.",
        rows: &[
            ".......",
            ".......",
            ".......",
            "H......",
            "......G",
            "#..../#",
            "...*/##",
            ".......",
        ],
        tray: &[(R, 3), (S, 1)],
        cargo: Cargo::Present,
        par: 2,
        solution: &[(0, 3, R), (2, 1, R)],
    },
    Level {
        name: "Conveyor Belt",
        hint: "A booster shoves the gift its own way, even from a dead stop.",
        rows: &[
            "...H...",
            ".......",
            ".......",
            "..###..",
            "....*..",
            ".......",
            ".......",
            "G......",
        ],
        tray: &[(BR, 1), (BL, 1), (S, 2)],
        cargo: Cargo::Present,
        par: 2,
        solution: &[(3, 6, BR), (6, 3, BL)],
    },
    Level {
        name: "Boing",
        hint: "A spring tosses the gift three rows up and one square onward.",
        rows: &[
            ".......",
            "....*.G",
            "....###",
            "H......",
            ".......",
            ".......",
            ".......",
            ".......",
        ],
        tray: &[(R, 1), (SP, 1), (S, 2)],
        cargo: Cargo::Present,
        par: 3,
        solution: &[(0, 3, R), (1, 3, SP), (2, 6, S)],
    },
    Level {
        name: "Handle With Care",
        hint: "Glass baubles smash if they drop more than one row onto anything hard. Ramps are soft.",
        rows: &[
            "H......",
            ".......",
            ".......",
            "...*...",
            ".......",
            ".......",
            ".......",
            "...#..G",
        ],
        tray: &[(R, 2), (L, 1), (S, 2)],
        cargo: Cargo::Bauble,
        par: 2,
        solution: &[(0, 3, R), (2, 3, L)],
    },
    Level {
        name: "Christmas Eve Rush",
        hint: "Everything at once. Good luck!",
        rows: &[
            "...H...",
            ".......",
            "##...*.",
            "G......",
            "##.....",
            "......*",
            ".......",
            "...#...",
        ],
        tray: &[(R, 1), (L, 2), (S, 1), (SP, 1)],
        cargo: Cargo::Bauble,
        par: 3,
        solution: &[(3, 5, R), (2, 1, SP), (6, 1, L)],
    },
];

/// Draw a board with a layout snapped in, for test output.
pub fn ascii(level: &Level, layout: &[(i32, i32, Piece)]) -> String {
    let mut rows: Vec<Vec<char>> = level.rows.iter().map(|r| r.chars().collect()).collect();
    let h = rows.len() as i32;
    for (x, y, piece) in layout {
        rows[(h - 1 - y) as usize][*x as usize] = match piece {
            Piece::Ramp(Dir::Right) => '\\',
            Piece::Ramp(Dir::Left) => '/',
            Piece::Shelf => '_',
            Piece::Booster(Dir::Right) => '>',
            Piece::Booster(Dir::Left) => '<',
            Piece::Spring => '^',
        };
    }
    rows.into_iter().map(|r| r.into_iter().collect::<String>() + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::solve;

    #[test]
    fn every_level_parses_with_a_hopper_a_sack_and_a_tray() {
        for level in &LEVELS {
            let board = level.board();
            assert_eq!(board.get(board.spawn.0, board.spawn.1), crate::sim::Cell::Hopper);
            assert_eq!(board.get(board.goal.0, board.goal.1), crate::sim::Cell::Goal);
            assert!(!level.tray.is_empty() && level.tray.len() <= 5, "{}", level.name);
            assert!(!level.hint.is_empty());
        }
    }

    #[test]
    fn no_level_solves_itself() {
        for level in &LEVELS {
            let puzzle = crate::puzzle::Puzzle::new(level);
            assert!(!puzzle.run().outcome.won(), "{} wins with no pieces", level.name);
        }
    }

    #[test]
    fn stored_solutions_earn_three_stars() {
        for level in &LEVELS {
            let mut puzzle = crate::puzzle::Puzzle::new(level);
            for (x, y, piece) in level.solution {
                assert_eq!(
                    puzzle.tap(*x, *y, Some(*piece)),
                    crate::puzzle::Tap::Placed(*piece),
                    "{}: cannot place {piece:?} at {x},{y}",
                    level.name
                );
            }
            let run = puzzle.run();
            assert_eq!(puzzle.stars(&run), 3, "{}: {:?}", level.name, run.outcome);
        }
    }

    #[test]
    fn par_is_the_true_minimum_for_every_bell() {
        for level in &LEVELS {
            let s = solve(level);
            assert!(!s.truncated, "{}: search too big to prove", level.name);
            assert_eq!(s.min_full, Some(level.par), "{}", level.name);
        }
    }

    #[test]
    #[ignore = "design aid: prints solver stats for every level"]
    fn report() {
        for (i, level) in LEVELS.iter().enumerate() {
            let s = solve(level);
            println!(
                "{:>2} {:<18} wins {:>5} full {:>5} min_win {:?} min_full {:?} x{} par {} explored {}{}",
                i + 1, level.name, s.wins, s.full_wins, s.min_win, s.min_full, s.min_full_count, level.par,
                s.explored, if s.truncated { " TRUNCATED" } else { "" }
            );
            if let Some(best) = &s.best {
                println!("{}", ascii(level, best));
            }
        }
    }
}
