//! Exhaustive layout search, used by the level tests to prove every level is fair.
//!
//! A piece only matters if the gift's run looks at its cell, so the search simulates the
//! current layout and tries pieces only in the cells that run probed. That keeps the search
//! tiny compared with trying every cell.

use std::collections::HashSet;

use crate::levels::Level;
use crate::puzzle::Puzzle;
use crate::sim::Piece;

pub type Layout = Vec<(i32, i32, Piece)>;

#[derive(Clone, Debug, Default)]
pub struct Solved {
    /// Distinct layouts that deliver the gift.
    pub wins: usize,
    /// Distinct layouts that deliver it and ring every bell.
    pub full_wins: usize,
    /// Fewest pieces that deliver the gift.
    pub min_win: Option<u8>,
    /// Fewest pieces that deliver it with every bell.
    pub min_full: Option<u8>,
    /// How many full solutions use that fewest number of pieces.
    pub min_full_count: usize,
    /// A smallest full solution.
    pub best: Option<Layout>,
    pub explored: usize,
    /// The search hit its size cap, so the counts are lower bounds.
    pub truncated: bool,
}

const CAP: usize = 4_000_000;

pub fn solve(level: &'static Level) -> Solved {
    let mut puzzle = Puzzle::new(level);
    let mut out = Solved::default();
    let mut seen = HashSet::new();
    search(&mut puzzle, &mut seen, &mut out);
    out
}

fn search(puzzle: &mut Puzzle, seen: &mut HashSet<Layout>, out: &mut Solved) {
    if out.explored >= CAP {
        out.truncated = true;
        return;
    }
    out.explored += 1;
    let run = puzzle.run();
    let used = puzzle.used();
    if run.outcome.won() {
        out.wins += 1;
        out.min_win = Some(out.min_win.map_or(used, |m| m.min(used)));
        if run.all_bells() {
            out.full_wins += 1;
            if out.min_full.is_none_or(|m| used < m) {
                out.min_full = Some(used);
                out.min_full_count = 0;
                out.best = Some(puzzle.board.placed());
            }
            if out.min_full == Some(used) {
                out.min_full_count += 1;
            }
        }
    }
    let mut cells: Vec<(i32, i32)> = run.probed.clone();
    cells.sort_unstable();
    cells.dedup();
    for (x, y) in cells {
        if !puzzle.board.can_place(x, y) {
            continue;
        }
        for piece in puzzle.tray() {
            if puzzle.stock_of(piece) == 0 {
                continue;
            }
            puzzle.tap(x, y, Some(piece));
            if seen.insert(puzzle.board.placed()) {
                search(puzzle, seen, out);
            }
            puzzle.tap(x, y, None);
        }
    }
}
