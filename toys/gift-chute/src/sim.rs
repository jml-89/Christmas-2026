//! Gift Chute's "on rails" marble simulation.
//!
//! The board is a grid of unit cells. A run is a pure function of the layout: the gift drops
//! out of the hopper and is walked cell by cell through a tiny state machine, producing a
//! polyline of path segments that the app merely animates. Nothing here is time-stepped, so
//! the same layout always gives exactly the same run.
//!
//! The rules, in player terms:
//! * Gifts fall straight down until something catches them.
//! * A ramp catches a falling gift and turns every row it fell (plus the ramp itself) into
//!   speed. Rolling down further ramps adds one speed each; rolling up one costs one.
//! * Shelves keep whatever speed the gift already had, but a gift that lands on a shelf with
//!   no speed just sits there.
//! * A gift leaving a ledge flies one cell per point of speed before it drops.
//! * Boosters shove the gift their way; springs toss it three rows up and one cell onward.

use glam::Vec2;

/// Speed is capped so flights stay readable on a small board.
pub const E_MAX: u8 = 4;
/// Minimum speed a booster leaves the gift with.
pub const BOOST_ENERGY: u8 = 2;
/// Rows a spring throws the gift upward.
pub const SPRING_LIFT: i32 = 3;
const MAX_SEGS: usize = 400;
const MAX_BOINGS: u32 = 6;
const GRAVITY: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dir {
    Left,
    Right,
}

impl Dir {
    pub fn dx(self) -> i32 {
        match self {
            Dir::Left => -1,
            Dir::Right => 1,
        }
    }
}

/// A snap-in track piece. Ramps and boosters are named for the way they send the gift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Piece {
    Ramp(Dir),
    Shelf,
    Booster(Dir),
    Spring,
}

impl Piece {
    pub const ALL: [Piece; 6] = [
        Piece::Ramp(Dir::Right),
        Piece::Ramp(Dir::Left),
        Piece::Shelf,
        Piece::Booster(Dir::Right),
        Piece::Booster(Dir::Left),
        Piece::Spring,
    ];

    pub fn index(self) -> usize {
        match self {
            Piece::Ramp(Dir::Right) => 0,
            Piece::Ramp(Dir::Left) => 1,
            Piece::Shelf => 2,
            Piece::Booster(Dir::Right) => 3,
            Piece::Booster(Dir::Left) => 4,
            Piece::Spring => 5,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Piece::Ramp(_) => "Ramp",
            Piece::Shelf => "Shelf",
            Piece::Booster(_) => "Booster",
            Piece::Spring => "Spring",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Empty,
    /// Solid crate: gifts roll along its top and bonk into its sides.
    Block,
    /// Where the gift comes from. Solid.
    Hopper,
    /// Santa's sack. Catches a gift arriving from any side.
    Goal,
    Track { piece: Piece, locked: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cargo {
    /// Sturdy wrapped present: survives any landing.
    Present,
    /// Glass bauble: shatters if it drops more than one row onto anything hard.
    Bauble,
}

impl Cargo {
    pub fn max_drop(self) -> u8 {
        match self {
            Cargo::Present => u8::MAX,
            Cargo::Bauble => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub w: i32,
    pub h: i32,
    cells: Vec<Cell>,
    pub bells: Vec<(i32, i32)>,
    pub spawn: (i32, i32),
    pub goal: (i32, i32),
}

impl Board {
    /// Parse rows of ASCII art, top row first.
    ///
    /// `.` empty, `#` block, `H` hopper, `G` goal, `*` bell, and locked track:
    /// `\` ramp right, `/` ramp left, `_` shelf, `>` `<` boosters, `^` spring.
    pub fn parse(rows: &[&str]) -> Board {
        let h = rows.len() as i32;
        let w = rows[0].chars().count() as i32;
        let mut board = Board {
            w,
            h,
            cells: vec![Cell::Empty; (w * h) as usize],
            bells: Vec::new(),
            spawn: (0, h - 1),
            goal: (w - 1, 0),
        };
        for (r, row) in rows.iter().enumerate() {
            assert_eq!(row.chars().count() as i32, w, "ragged board row {r}");
            let y = h - 1 - r as i32;
            for (x, ch) in row.chars().enumerate() {
                let x = x as i32;
                let locked = |piece| Cell::Track { piece, locked: true };
                let cell = match ch {
                    '.' => Cell::Empty,
                    '#' => Cell::Block,
                    'H' => {
                        board.spawn = (x, y);
                        Cell::Hopper
                    }
                    'G' => {
                        board.goal = (x, y);
                        Cell::Goal
                    }
                    '*' => {
                        board.bells.push((x, y));
                        Cell::Empty
                    }
                    '\\' => locked(Piece::Ramp(Dir::Right)),
                    '/' => locked(Piece::Ramp(Dir::Left)),
                    '_' => locked(Piece::Shelf),
                    '>' => locked(Piece::Booster(Dir::Right)),
                    '<' => locked(Piece::Booster(Dir::Left)),
                    '^' => locked(Piece::Spring),
                    other => panic!("unknown board glyph {other:?}"),
                };
                board.cells[(y * w + x) as usize] = cell;
            }
        }
        board
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && x < self.w && y >= 0 && y < self.h
    }

    /// Cell contents; everything outside the board is solid (walls, floor and ceiling).
    pub fn get(&self, x: i32, y: i32) -> Cell {
        if self.in_bounds(x, y) {
            self.cells[(y * self.w + x) as usize]
        } else {
            Cell::Block
        }
    }

    pub fn can_place(&self, x: i32, y: i32) -> bool {
        self.in_bounds(x, y) && self.get(x, y) == Cell::Empty
    }

    pub fn place(&mut self, x: i32, y: i32, piece: Piece) -> bool {
        if !self.can_place(x, y) {
            return false;
        }
        self.cells[(y * self.w + x) as usize] = Cell::Track { piece, locked: false };
        true
    }

    /// Lift a player-placed piece back off the board.
    pub fn remove(&mut self, x: i32, y: i32) -> Option<Piece> {
        match self.get(x, y) {
            Cell::Track { piece, locked: false } if self.in_bounds(x, y) => {
                self.cells[(y * self.w + x) as usize] = Cell::Empty;
                Some(piece)
            }
            _ => None,
        }
    }

    /// Every player-placed piece, in a stable order.
    pub fn placed(&self) -> Vec<(i32, i32, Piece)> {
        let mut out = Vec::new();
        for y in 0..self.h {
            for x in 0..self.w {
                if let Cell::Track { piece, locked: false } = self.get(x, y) {
                    out.push((x, y, piece));
                }
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Fall,
    /// Leaving a ledge with no flight left: the turn from rolling into falling.
    Tip,
    Roll,
    /// Rolling down a ramp.
    Slide,
    /// Rolling up a ramp.
    Climb,
    /// Flying level across a gap.
    Hop,
    /// Thrown upward by a spring.
    Launch,
    /// Sideways nudge at the top of a spring toss.
    Drift,
    /// Dropping into the sack.
    Settle,
}

/// One straight piece of the gift's path, traced by the point where the gift touches down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub from: Vec2,
    pub to: Vec2,
    pub motion: Motion,
    /// Speed the gift carries along this segment.
    pub energy: u8,
    /// Seconds the segment takes to play back.
    pub dur: f32,
    /// For hops: progress through the whole flight at the start and end of this segment, and
    /// how many cells the flight spans. Lets the renderer draw one smooth arc.
    pub arc: (f32, f32, f32),
}

impl Seg {
    /// Touch-down point at `t` in `0..=1`, including the hop arc.
    pub fn at(&self, t: f32) -> Vec2 {
        let t = t.clamp(0.0, 1.0);
        let mut p = self.from.lerp(self.to, t);
        if self.motion == Motion::Hop {
            let u = self.arc.0 + (self.arc.1 - self.arc.0) * t;
            p.y += (u * std::f32::consts::PI).sin() * (0.1 + 0.07 * self.arc.2);
        }
        p
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A ramp caught a falling gift after `rows` rows.
    Catch { rows: u8 },
    /// A hard landing after `rows` rows.
    Thud { rows: u8 },
    Boost,
    Boing,
    Bell { index: usize },
    /// The gift left a ledge with enough speed to fly.
    Takeoff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Delivered,
    /// A fragile gift dropped too far onto something hard.
    Smashed,
    /// Landed with no speed and nowhere to roll.
    Stuck,
    /// Rolled into a wall, a crate or the back of a ramp.
    Blocked,
    /// Not enough speed to climb a ramp.
    Stalled,
    /// Bouncing or shuttling forever.
    Lost,
}

impl Outcome {
    pub fn won(self) -> bool {
        self == Outcome::Delivered
    }

    /// One-line explanation for the player.
    pub fn message(self) -> &'static str {
        match self {
            Outcome::Delivered => "Delivered!",
            Outcome::Smashed => "Smashed! Baubles can only drop one row onto something hard.",
            Outcome::Stuck => "Stopped dead. A ramp would get it rolling.",
            Outcome::Blocked => "Bonk! Something is in the way.",
            Outcome::Stalled => "Too slow to climb that ramp.",
            Outcome::Lost => "Going round in circles!",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub segs: Vec<Seg>,
    /// Events, tagged with the index of the segment at whose start they happen. Events with
    /// an index equal to `segs.len()` happen at the very end of the run.
    pub events: Vec<(usize, Event)>,
    pub outcome: Outcome,
    /// Which of the board's bells were collected.
    pub bells: Vec<bool>,
    /// Every cell the run looked at, in order. Pieces anywhere else cannot change the run.
    pub probed: Vec<(i32, i32)>,
    /// Where the gift ends up.
    pub end: Vec2,
}

impl Run {
    pub fn duration(&self) -> f32 {
        self.segs.iter().map(|s| s.dur).sum()
    }

    pub fn bells_collected(&self) -> usize {
        self.bells.iter().filter(|b| **b).count()
    }

    pub fn all_bells(&self) -> bool {
        self.bells.iter().all(|b| *b)
    }
}

enum State {
    /// Touch-down point is the top-centre of cell `(cx, cy)`, about to drop into it.
    Fall { cx: i32, cy: i32, rows: u8, dir: Option<Dir>, e: u8 },
    /// Touch-down point is on the entry edge of `(cx, cy)` at its floor level.
    /// `hop` is `Some(n)` while airborne with `n` more cells of flight left.
    Roll { cx: i32, cy: i32, dir: Dir, e: u8, hop: Option<u8> },
    Done(Outcome),
}

struct Tracer<'a> {
    board: &'a Board,
    cargo: Cargo,
    run: Run,
    pos: Vec2,
    boings: u32,
}

impl Tracer<'_> {
    fn probe(&mut self, x: i32, y: i32) -> Cell {
        self.run.probed.push((x, y));
        self.board.get(x, y)
    }

    fn event(&mut self, ev: Event) {
        self.run.events.push((self.run.segs.len(), ev));
    }

    /// Ring any bell in a cell the gift passes through.
    fn visit(&mut self, x: i32, y: i32) {
        for i in 0..self.board.bells.len() {
            if self.board.bells[i] == (x, y) && !self.run.bells[i] {
                self.run.bells[i] = true;
                self.event(Event::Bell { index: i });
            }
        }
    }

    fn seg(&mut self, to: Vec2, motion: Motion, energy: u8, dur: f32) {
        self.run.segs.push(Seg {
            from: self.pos,
            to,
            motion,
            energy,
            dur: dur.max(0.02),
            arc: (0.0, 1.0, 1.0),
        });
        self.pos = to;
    }

    fn roll_to(&mut self, to: Vec2, motion: Motion, e: u8) {
        let len = (to - self.pos).length();
        let speed = match motion {
            Motion::Climb => 1.9 + 0.9 * e as f32,
            Motion::Slide => 2.6 + 1.1 * e as f32,
            _ => 2.4 + 1.25 * e as f32,
        };
        self.seg(to, motion, e, len / speed);
    }

    /// Drop from the current point to height `y`, having already fallen `rows` whole rows.
    fn fall_to(&mut self, y: f32, rows: u8, e: u8) {
        let dist = (self.pos.y - y).max(0.0);
        let t0 = (2.0 * rows as f32 / GRAVITY).sqrt();
        let t1 = (2.0 * (rows as f32 + dist) / GRAVITY).sqrt();
        let to = Vec2::new(self.pos.x, y);
        self.seg(to, Motion::Fall, e, t1 - t0);
    }

    /// A hard landing in cell `(cx, cy)`; the gift is at the centre of its floor.
    fn thud(&mut self, cx: i32, cy: i32, rows: u8, dir: Option<Dir>, e: u8) -> State {
        self.event(Event::Thud { rows });
        self.visit(cx, cy);
        if rows > self.cargo.max_drop() {
            return State::Done(Outcome::Smashed);
        }
        let (mut dir, mut e) = (dir, e);
        if let Cell::Track { piece: Piece::Booster(d), .. } = self.board.get(cx, cy) {
            self.event(Event::Boost);
            dir = Some(d);
            e = e.max(BOOST_ENERGY);
        }
        match dir {
            Some(d) if e > 0 => {
                let edge = Vec2::new(cx as f32 + if d == Dir::Right { 1.0 } else { 0.0 }, cy as f32);
                self.roll_to(edge, Motion::Roll, e);
                State::Roll { cx: cx + d.dx(), cy, dir: d, e, hop: None }
            }
            _ => State::Done(Outcome::Stuck),
        }
    }

    fn spring(&mut self, cx: i32, cy: i32, dir: Option<Dir>, e: u8) -> State {
        self.event(Event::Boing);
        self.boings += 1;
        if self.boings > MAX_BOINGS {
            return State::Done(Outcome::Lost);
        }
        let mut top = cy;
        for y in cy + 1..=cy + SPRING_LIFT {
            if self.probe(cx, y) != Cell::Empty {
                break;
            }
            top = y;
        }
        if top == cy {
            return State::Done(Outcome::Blocked);
        }
        for y in cy + 1..=top {
            self.visit(cx, y);
        }
        let apex = Vec2::new(cx as f32 + 0.5, top as f32);
        self.seg(apex, Motion::Launch, e, 0.16 + 0.07 * (top - cy) as f32);
        match dir {
            Some(d) => {
                let edge = Vec2::new(cx as f32 + if d == Dir::Right { 1.0 } else { 0.0 }, top as f32);
                self.seg(edge, Motion::Drift, e, 0.14);
                State::Roll { cx: cx + d.dx(), cy: top, dir: d, e, hop: Some(0) }
            }
            // Straight up, straight back down.
            None => State::Fall { cx, cy: top - 1, rows: 0, dir: None, e },
        }
    }

    fn step_fall(&mut self, cx: i32, cy: i32, rows: u8, dir: Option<Dir>, e: u8) -> State {
        let mid = cx as f32 + 0.5;
        match self.probe(cx, cy) {
            Cell::Empty => {
                self.visit(cx, cy);
                self.fall_to(cy as f32, rows, e);
                State::Fall { cx, cy: cy - 1, rows: rows.saturating_add(1), dir, e }
            }
            Cell::Block | Cell::Hopper => self.thud(cx, cy + 1, rows, dir, e),
            Cell::Goal => {
                self.seg(Vec2::new(mid, cy as f32 + 0.3), Motion::Settle, e, 0.16);
                State::Done(Outcome::Delivered)
            }
            Cell::Track { piece, .. } => match piece {
                Piece::Shelf | Piece::Booster(_) => {
                    self.fall_to(cy as f32, rows, e);
                    self.thud(cx, cy, rows.saturating_add(1), dir, e)
                }
                Piece::Ramp(d) => {
                    self.fall_to(cy as f32 + 0.5, rows, e);
                    let rows = rows.saturating_add(1);
                    self.event(Event::Catch { rows });
                    self.visit(cx, cy);
                    let e = e.saturating_add(rows).min(E_MAX);
                    let low = Vec2::new(cx as f32 + if d == Dir::Right { 1.0 } else { 0.0 }, cy as f32);
                    self.roll_to(low, Motion::Slide, e);
                    State::Roll { cx: cx + d.dx(), cy, dir: d, e, hop: None }
                }
                Piece::Spring => {
                    self.fall_to(cy as f32 + 0.3, rows, e);
                    self.spring(cx, cy, dir, e)
                }
            },
        }
    }

    fn step_roll(&mut self, cx: i32, cy: i32, dir: Dir, e: u8, hop: Option<u8>) -> State {
        let dx = dir.dx();
        let exit = Vec2::new(cx as f32 + if dir == Dir::Right { 1.0 } else { 0.0 }, cy as f32);
        let mid = cx as f32 + 0.5;
        let onward = |e: u8, hop: Option<u8>| State::Roll { cx: cx + dx, cy, dir, e, hop };
        match self.probe(cx, cy) {
            Cell::Goal => {
                self.seg(Vec2::new(mid, cy as f32 + 0.3), Motion::Settle, e, 0.16);
                State::Done(Outcome::Delivered)
            }
            Cell::Block | Cell::Hopper => State::Done(Outcome::Blocked),
            Cell::Track { piece, .. } => match piece {
                Piece::Shelf => {
                    self.visit(cx, cy);
                    self.roll_to(exit, Motion::Roll, e);
                    onward(e, None)
                }
                Piece::Booster(d) => {
                    self.visit(cx, cy);
                    self.event(Event::Boost);
                    let e = e.max(BOOST_ENERGY);
                    if d == dir {
                        self.roll_to(exit, Motion::Roll, e);
                        onward(e, None)
                    } else {
                        // Shoved straight back out the way it came.
                        let entry = self.pos;
                        self.roll_to(Vec2::new(mid, cy as f32), Motion::Roll, 1);
                        self.roll_to(entry, Motion::Roll, e);
                        State::Roll { cx: cx - dx, cy, dir: d, e, hop: None }
                    }
                }
                Piece::Spring => {
                    self.visit(cx, cy);
                    self.roll_to(Vec2::new(mid, cy as f32 + 0.3), Motion::Roll, e);
                    self.spring(cx, cy, Some(dir), e)
                }
                // The tall end of a ramp that slopes away from us is a wall.
                Piece::Ramp(d) if d == dir => State::Done(Outcome::Blocked),
                Piece::Ramp(_) => {
                    if e == 0 {
                        return State::Done(Outcome::Stalled);
                    }
                    self.visit(cx, cy);
                    let e = e - 1;
                    self.roll_to(exit + Vec2::Y, Motion::Climb, e);
                    State::Roll { cx: cx + dx, cy: cy + 1, dir, e, hop: None }
                }
            },
            Cell::Empty => {
                self.visit(cx, cy);
                let below = self.probe(cx, cy - 1);
                if matches!(below, Cell::Block | Cell::Hopper) {
                    self.roll_to(exit, Motion::Roll, e);
                    return onward(e, None);
                }
                if below == (Cell::Track { piece: Piece::Ramp(dir), locked: true })
                    || below == (Cell::Track { piece: Piece::Ramp(dir), locked: false })
                {
                    // The floor falls away into a ramp heading our way: roll straight onto it.
                    self.visit(cx, cy - 1);
                    let e = (e + 1).min(E_MAX);
                    self.roll_to(exit - Vec2::Y, Motion::Slide, e);
                    return State::Roll { cx: cx + dx, cy: cy - 1, dir, e, hop: None };
                }
                let flight = match hop {
                    Some(n) => n,
                    None => {
                        if e > 0 {
                            self.event(Event::Takeoff);
                        }
                        e
                    }
                };
                if flight > 0 {
                    self.roll_to(exit, Motion::Hop, e);
                    onward(e, Some(flight - 1))
                } else {
                    self.seg(Vec2::new(mid, cy as f32), Motion::Tip, e, 0.11);
                    State::Fall { cx, cy: cy - 1, rows: 0, dir: Some(dir), e }
                }
            }
        }
    }
}

/// Give each run of consecutive hop segments one shared arc.
fn shape_hops(segs: &mut [Seg]) {
    let mut i = 0;
    while i < segs.len() {
        if segs[i].motion != Motion::Hop {
            i += 1;
            continue;
        }
        let start = i;
        while i < segs.len() && segs[i].motion == Motion::Hop {
            i += 1;
        }
        let n = (i - start) as f32;
        for (k, seg) in segs[start..i].iter_mut().enumerate() {
            seg.arc = (k as f32 / n, (k as f32 + 1.0) / n, n);
        }
    }
}

/// Trace the gift's whole journey through `board`.
pub fn simulate(board: &Board, cargo: Cargo) -> Run {
    let (sx, sy) = board.spawn;
    let start = Vec2::new(sx as f32 + 0.5, sy as f32);
    let mut tracer = Tracer {
        board,
        cargo,
        run: Run {
            segs: Vec::new(),
            events: Vec::new(),
            outcome: Outcome::Lost,
            bells: vec![false; board.bells.len()],
            probed: Vec::new(),
            end: start,
        },
        pos: start,
        boings: 0,
    };
    let mut state = State::Fall { cx: sx, cy: sy - 1, rows: 0, dir: None, e: 0 };
    let outcome = loop {
        if tracer.run.segs.len() >= MAX_SEGS {
            break Outcome::Lost;
        }
        state = match state {
            State::Fall { cx, cy, rows, dir, e } => tracer.step_fall(cx, cy, rows, dir, e),
            State::Roll { cx, cy, dir, e, hop } => tracer.step_roll(cx, cy, dir, e, hop),
            State::Done(outcome) => break outcome,
        };
    };
    let mut run = tracer.run;
    run.outcome = outcome;
    run.end = tracer.pos;
    shape_hops(&mut run.segs);
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(rows: &[&str]) -> Run {
        simulate(&Board::parse(rows), Cargo::Present)
    }

    #[test]
    fn a_bare_drop_lands_dead_on_the_floor() {
        let r = run(&["H...", "....", "...G"]);
        assert_eq!(r.outcome, Outcome::Stuck);
        assert_eq!(r.end, Vec2::new(0.5, 0.0));
    }

    #[test]
    fn dropping_straight_into_the_sack_delivers() {
        let r = run(&["H", ".", "G"]);
        assert_eq!(r.outcome, Outcome::Delivered);
    }

    #[test]
    fn a_ramp_turns_the_drop_into_flight() {
        // Falls one row onto the ramp (speed 1), flies one cell, drops into the sack column.
        let r = run(&["H...", "\\...", "....", "..G."]);
        assert_eq!(r.outcome, Outcome::Delivered);
        assert!(r.segs.iter().any(|s| s.motion == Motion::Hop));
    }

    #[test]
    fn a_higher_drop_flies_further() {
        let near = run(&["H....", "\\....", ".....", ".....", "..G.."]);
        assert_eq!(near.outcome, Outcome::Delivered);
        let far = run(&["H....", ".....", "\\....", ".....", "...G."]);
        assert_eq!(far.outcome, Outcome::Delivered);
        let overshoot = run(&["H....", ".....", "\\....", ".....", "..G.."]);
        assert_ne!(overshoot.outcome, Outcome::Delivered);
    }

    #[test]
    fn shelves_carry_speed_and_dead_drops_stick() {
        let r = run(&["H....", "\\___G"]);
        assert_eq!(r.outcome, Outcome::Delivered);
        let dead = run(&["H....", "_...G"]);
        assert_eq!(dead.outcome, Outcome::Stuck);
    }

    #[test]
    fn ramps_chain_into_a_slide() {
        let r = run(&["H....", "\\....", ".\\...", "..\\..", "...__", "....."]);
        // Three ramps: speed 3 by the bottom, then rolls the shelves and bonks the wall.
        assert_eq!(r.outcome, Outcome::Blocked);
        assert_eq!(r.segs.iter().filter(|s| s.motion == Motion::Slide).count(), 3);
        assert_eq!(r.segs.last().unwrap().energy, 3);
    }

    #[test]
    fn climbing_costs_speed() {
        // Speed 1 off the catch ramp is spent on the climb, so the gift tips off the top
        // and lands dead on the floor one column further on.
        let r = run(&["H.....", "\\_/...", "......"]);
        assert_eq!(r.outcome, Outcome::Stuck);
        assert_eq!(r.end, Vec2::new(3.5, 0.0));
        assert_eq!(r.segs.iter().filter(|s| s.motion == Motion::Climb).count(), 1);
    }

    #[test]
    fn too_slow_to_climb_stalls() {
        // A second ramp at the top of the first needs speed the gift no longer has.
        let r = run(&["H../.", "\\_/..", "....."]);
        assert_eq!(r.outcome, Outcome::Stalled);
        // A booster gives speed 2: enough for both.
        let boosted = run(&["H../.", ">_/..", "....."]);
        assert_eq!(boosted.segs.iter().filter(|s| s.motion == Motion::Climb).count(), 2);
    }

    #[test]
    fn the_back_of_a_ramp_is_a_wall() {
        let r = run(&["H...", "\\_\\.", "...."]);
        assert_eq!(r.outcome, Outcome::Blocked);
    }

    #[test]
    fn boosters_start_a_dead_gift_and_turn_it_round() {
        let r = run(&["H...", ">__G"]);
        assert_eq!(r.outcome, Outcome::Delivered);
        let back = run(&["..H.", "G_\\<"]);
        assert_eq!(back.outcome, Outcome::Delivered);
    }

    #[test]
    fn springs_toss_up_and_over() {
        let r = run(&[".....", ".._G.", "H....", ".....", "\\^..."]);
        assert_eq!(r.outcome, Outcome::Delivered);
        assert!(r.events.iter().any(|(_, e)| *e == Event::Boing));
    }

    #[test]
    fn a_spring_with_no_heading_bounces_forever() {
        let r = run(&["H", ".", ".", "^"]);
        assert_eq!(r.outcome, Outcome::Lost);
    }

    #[test]
    fn facing_boosters_are_caught_as_a_loop() {
        let r = run(&["H..", "><."]);
        assert_eq!(r.outcome, Outcome::Lost);
    }

    #[test]
    fn baubles_smash_on_long_hard_drops_but_ramps_catch_them() {
        let board = Board::parse(&["H...", "....", "....", ">__G"]);
        assert_eq!(simulate(&board, Cargo::Present).outcome, Outcome::Delivered);
        assert_eq!(simulate(&board, Cargo::Bauble).outcome, Outcome::Smashed);
        let caught = Board::parse(&["H....", ".....", ".....", "\\___G"]);
        assert_eq!(simulate(&caught, Cargo::Bauble).outcome, Outcome::Delivered);
    }

    #[test]
    fn bells_ring_when_the_gift_passes_through() {
        let r = run(&["H....", "\\*.*.", ".....", "..G.*"]);
        assert_eq!(r.bells, vec![true, false, false]);
        assert!(!r.all_bells());
    }

    #[test]
    fn crates_make_a_floor() {
        let r = run(&["H....", "\\...G", ".###."]);
        assert_eq!(r.outcome, Outcome::Delivered);
        assert!(r.segs.iter().all(|s| s.motion != Motion::Hop));
    }

    #[test]
    fn the_path_is_continuous_and_takes_time() {
        let r = run(&["H.....", "\\.....", "......", ".._/..", "......", ".....G"]);
        for pair in r.segs.windows(2) {
            assert!((pair[0].to - pair[1].from).length() < 1e-5);
        }
        assert!(r.segs.iter().all(|s| s.dur > 0.0));
        assert!(r.duration() < 20.0);
    }

    #[test]
    fn pieces_off_the_probed_path_change_nothing() {
        let board = Board::parse(&["H.....", "\\.....", "......", "......", "...G.."]);
        let base = simulate(&board, Cargo::Present);
        for y in 0..board.h {
            for x in 0..board.w {
                if base.probed.contains(&(x, y)) || !board.can_place(x, y) {
                    continue;
                }
                for piece in Piece::ALL {
                    let mut b = board.clone();
                    b.place(x, y, piece);
                    let r = simulate(&b, Cargo::Present);
                    assert_eq!(r.segs, base.segs, "piece at {x},{y} changed the run");
                }
            }
        }
    }

    #[test]
    fn placing_and_removing_respects_locks() {
        let mut board = Board::parse(&["H..", "\\.G"]);
        assert!(!board.place(0, 0, Piece::Shelf));
        assert!(board.remove(0, 0).is_none());
        assert!(board.place(1, 0, Piece::Shelf));
        assert_eq!(board.placed(), vec![(1, 0, Piece::Shelf)]);
        assert_eq!(board.remove(1, 0), Some(Piece::Shelf));
        assert!(!board.place(2, 0, Piece::Shelf));
        assert!(!board.place(5, 5, Piece::Shelf));
    }
}
