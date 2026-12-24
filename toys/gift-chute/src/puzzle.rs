//! A level being worked on: the board, the tray of spare pieces, and the star rules.

use crate::levels::Level;
use crate::sim::{Board, Cell, Piece, Run, simulate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Placed(Piece),
    /// A piece was lifted back into the tray.
    Lifted(Piece),
    /// Nothing selected, or none of that piece left.
    OutOfStock,
    /// The cell holds something that cannot be moved.
    Fixed,
    Outside,
}

#[derive(Clone, Debug)]
pub struct Puzzle {
    pub level: &'static Level,
    pub board: Board,
    /// Spare pieces left in the tray, indexed by `Piece::index`.
    pub stock: [u8; 6],
}

impl Puzzle {
    pub fn new(level: &'static Level) -> Self {
        let mut stock = [0; 6];
        for (piece, count) in level.tray {
            stock[piece.index()] += count;
        }
        Self { level, board: level.board(), stock }
    }

    /// The pieces this level's tray offers, in tray order.
    pub fn tray(&self) -> Vec<Piece> {
        self.level.tray.iter().map(|(p, _)| *p).collect()
    }

    pub fn stock_of(&self, piece: Piece) -> u8 {
        self.stock[piece.index()]
    }

    /// Tap a board cell with `selected` in hand: fill an empty cell, or lift a placed piece.
    pub fn tap(&mut self, x: i32, y: i32, selected: Option<Piece>) -> Tap {
        if !self.board.in_bounds(x, y) {
            return Tap::Outside;
        }
        match self.board.get(x, y) {
            Cell::Empty => match selected {
                Some(piece) if self.stock[piece.index()] > 0 => {
                    self.board.place(x, y, piece);
                    self.stock[piece.index()] -= 1;
                    Tap::Placed(piece)
                }
                _ => Tap::OutOfStock,
            },
            Cell::Track { locked: false, .. } => {
                let piece = self.board.remove(x, y).expect("unlocked track lifts");
                self.stock[piece.index()] += 1;
                Tap::Lifted(piece)
            }
            _ => Tap::Fixed,
        }
    }

    pub fn clear(&mut self) {
        for (x, y, _) in self.board.placed() {
            self.tap(x, y, None);
        }
    }

    pub fn used(&self) -> u8 {
        self.board.placed().len() as u8
    }

    pub fn run(&self) -> Run {
        simulate(&self.board, self.level.cargo)
    }

    /// One star for delivering, one for ringing every bell, one for staying within par.
    pub fn stars(&self, run: &Run) -> u8 {
        if !run.outcome.won() {
            return 0;
        }
        1 + run.all_bells() as u8 + (self.used() <= self.level.par) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::LEVELS;
    use crate::sim::Dir;

    #[test]
    fn tapping_places_lifts_and_tracks_stock() {
        let mut p = Puzzle::new(&LEVELS[0]);
        let ramp = Piece::Ramp(Dir::Right);
        let start = p.stock_of(ramp);
        assert!(start > 0);
        let (sx, sy) = p.board.spawn;
        assert_eq!(p.tap(sx, sy, Some(ramp)), Tap::Fixed);
        assert_eq!(p.tap(-1, 0, Some(ramp)), Tap::Outside);
        assert_eq!(p.tap(sx, sy - 1, None), Tap::OutOfStock);
        assert_eq!(p.tap(sx, sy - 1, Some(ramp)), Tap::Placed(ramp));
        assert_eq!(p.stock_of(ramp), start - 1);
        assert_eq!(p.used(), 1);
        assert_eq!(p.tap(sx, sy - 1, Some(ramp)), Tap::Lifted(ramp));
        assert_eq!(p.stock_of(ramp), start);
        assert_eq!(p.used(), 0);
    }

    #[test]
    fn stock_runs_out_and_clear_returns_everything() {
        let mut p = Puzzle::new(&LEVELS[0]);
        let piece = p.tray()[0];
        let total = p.stock_of(piece);
        let mut placed = 0;
        'fill: for y in 0..p.board.h {
            for x in 0..p.board.w {
                if p.tap(x, y, Some(piece)) == Tap::Placed(piece) {
                    placed += 1;
                } else if p.board.can_place(x, y) {
                    assert_eq!(p.stock_of(piece), 0);
                    break 'fill;
                }
            }
        }
        assert_eq!(placed, total);
        p.clear();
        assert_eq!(p.stock_of(piece), total);
        assert_eq!(p.used(), 0);
    }
}
