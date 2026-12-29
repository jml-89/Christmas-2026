//! Yeti Surflympics: a three-wave heat of one-button surfing, scored by three penguin judges.
//!
//! The yeti rides a peeling wave from left to right with the breaking curl chasing it. The one
//! button leans the board: **hold** to carve up the face, **let go** to drop back down it.
//! Everything else follows from the line that draws:
//!
//! - High on the face the wave pushes hardest, so a high line is fast and the trough is slow.
//!   Dropping trades height for speed, and climbing spends it.
//! - Turning back down from high on the face is a **top turn**. The closer to the lip, the more
//!   face it covered and the nearer the curl, the more it is worth.
//! - Carrying speed up through the lip is an **air**. Each fresh press in the air commits to one
//!   full spin, which has to be finished before the landing.
//! - In a barrel section the lip throws over just ahead of the curl. Riding under it is
//!   **tube time**, and anywhere close to the curl counts as riding the pocket.
//!
//! Nothing is sprung on the player: the wave's sections ([`SectionKind`]) are fixed when the
//! wave is made and can be read far ahead, and the only clock is the curl, which is always in
//! plain sight. What is asked for is a plan (where to turn, where to launch, how much room the
//! curl leaves) rather than a reflex.
//!
//! Three judges each keep to one thing ([`Judge`]): turns, airs, and commitment. Each has
//! sharply diminishing returns, so a ride that only does one of them scores badly however well
//! it does it. A wave's score is the judges' mean, less [`FALL_PENALTY`] for a wipeout, and the
//! heat counts the best [`COUNTING_WAVES`] of [`WAVES_PER_HEAT`], so one wave can be gambled.

use std::f32::consts::TAU;

use engine::sim::Rng;

/// Waves ridden in a heat, and how many of them count towards its total.
pub const WAVES_PER_HEAT: usize = 3;
pub const COUNTING_WAVES: usize = 2;

/// Lean rates, radians per second: carving up the face (button held) and dropping (released).
pub const TURN_UP: f32 = 3.0;
pub const TURN_DOWN: f32 = 2.7;
/// How quickly the lean answers the button, 1/s.
pub const TURN_RESPONSE: f32 = 14.0;
/// Heading limits, radians from "straight along the wave": the yeti never turns back.
pub const HEADING_MAX: f32 = 1.05;
pub const HEADING_MIN: f32 = -1.0;

/// Gravity along the face, m/s².
pub const FACE_GRAVITY: f32 = 7.0;
/// The wave's push at the trough and at the lip, m/s².
pub const THRUST_LOW: f32 = 1.0;
pub const THRUST_HIGH: f32 = 4.8;
/// Extra push for driving the board across the face on its rail, m/s² at straight up or down:
/// carving makes speed that trimming in a straight line does not.
pub const THRUST_RAIL: f32 = 3.4;
/// Quadratic water drag, 1/m.
pub const DRAG: f32 = 0.012;
/// Speed scrubbed by leaning hard, m/s² per rad/s.
pub const TURN_DRAG: f32 = 0.22;
/// The flat water in front of the wave: how far out it can be ridden (m) and its drag (1/s).
pub const FLAT_DEPTH: f32 = 3.5;
pub const FLAT_DRAG: f32 = 0.45;
/// The flats never slow the board below this: there is always enough way on to climb back.
pub const FLAT_SPEED: f32 = 8.5;
pub const MIN_SPEED: f32 = 5.0;
pub const MAX_SPEED: f32 = 30.0;
/// Below this speed the board will not climb: the nose falls away.
pub const STALL_SPEED: f32 = 6.5;

/// Leaving the lip takes an attack: at least this heading (radians) and this much speed up the
/// face (m/s). Anything gentler rides along the top of the wave instead, so a high line is a
/// safe line and an air is always meant.
pub const LAUNCH_HEADING: f32 = 0.7;
pub const LAUNCH_MIN: f32 = 5.0;
/// Share of the speed up the face that becomes lift.
pub const LAUNCH_LIFT: f32 = 0.85;
/// Extra lift off a bowl's lip.
pub const BOWL_KICK: f32 = 0.28;
pub const AIR_GRAVITY: f32 = 20.0;
/// Seconds one full spin takes.
pub const SPIN_TIME: f32 = 0.6;
pub const MAX_SPINS: u32 = 3;
/// A spin this close to finished (radians) is landed anyway, sketchily.
pub const SKETCHY_SPIN: f32 = 1.0;
/// Heading on touching down: dropping back in.
pub const LAND_HEADING: f32 = -0.85;

/// Curl speeds by section, m/s (for a wave of [`REFERENCE_FACE`]).
pub const PEEL_WALL: f32 = 14.0;
pub const PEEL_BOWL: f32 = 13.0;
pub const PEEL_BARREL: f32 = 17.0;
/// Face length (trough to lip, metres along the face) the peel speeds are quoted for.
pub const REFERENCE_FACE: f32 = 8.5;
/// How far ahead of the curl a barrel's lip throws over, m.
pub const TUBE_LENGTH: f32 = 8.0;
/// The push of the foam ball on a board in the tube, m/s²: a steady shove that grows from the
/// tube's mouth back to the curl, plus a hard one right at the back. The first makes a line in
/// there holdable (sit lower and the yeti settles deeper, sit higher and it is squeezed out of
/// the front); the second means only a board that came in far too slowly is swallowed.
pub const TUBE_PUSH: f32 = 2.2;
pub const TUBE_WALL: f32 = 10.0;
/// The band of the face (as a share of trough-to-lip) that is under the thrown lip.
pub const TUBE_BAND: (f32, f32) = (0.25, 0.86);
/// How high the thrown lip lets the board climb: pressed against the roof is not in the tube.
pub const TUBE_ROOF: f32 = 0.93;
/// Within this distance of the curl is "the pocket", m.
pub const POCKET: f32 = 16.0;
/// How far behind the curl line the foam is survivable, m.
pub const CATCH_SLACK: f32 = 1.0;
/// Past this distance ahead of the curl the wave has not stood up yet and starts to flatten.
pub const SHOULDER_START: f32 = 38.0;
pub const SHOULDER_END: f32 = 105.0;
/// Where the yeti drops in, metres ahead of the curl.
pub const DROP_IN_GAP: f32 = 18.0;
/// The wave starts peeling at this share of its pace and takes this many seconds to reach it.
pub const PEEL_START: (f32, f32) = (0.6, 4.0);

/// Wave-score points lost to a wipeout.
pub const FALL_PENALTY: f32 = 1.0;
/// Seconds of tumbling after a wipeout before the cards come up.
pub const TUMBLE_TIME: f32 = 1.5;
/// Seconds the cards stay up before a press can start the next wave.
pub const LINEUP_MIN: f32 = 1.1;

/// How much judged work earns about 6.3 from each judge.
pub const RIP_SCALE: f32 = 12.0;
pub const LOFT_SCALE: f32 = 5.5;
pub const DEEP_SCALE: f32 = 4.0;
/// Commitment credit per second in the tube: at its mouth, and right back at the curl.
pub const TUBE_RATE: (f32, f32) = (0.6, 1.6);
/// Commitment credit per second in the pocket.
pub const POCKET_RATE: f32 = 0.05;
/// Air credit for 0, 1, 2 and 3 spins.
pub const SPIN_VALUE: [f32; 4] = [0.0, 1.5, 3.8, 7.0];
/// What a repeat of an air already landed on this wave is worth, per repeat.
pub const REPEAT_AIR: f32 = 0.6;

/// Heat totals (tenths of a point, out of 200) for bronze, silver, gold and platinum.
pub const MEDAL_TENTHS: [u32; 4] = [60, 95, 125, 150];

pub const DEFAULT_SEED: u64 = 2026_1225;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Medal {
    None,
    Bronze,
    Silver,
    Gold,
    Platinum,
}

pub fn medal_for(tenths: u32) -> Medal {
    match MEDAL_TENTHS.iter().filter(|&&t| tenths >= t).count() {
        0 => Medal::None,
        1 => Medal::Bronze,
        2 => Medal::Silver,
        3 => Medal::Gold,
        _ => Medal::Platinum,
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A judge's score (0..10) for `sum` of judged work: every extra bit is worth less.
pub fn judge(sum: f32, scale: f32) -> f32 {
    10.0 * (1.0 - (-sum.max(0.0) / scale).exp())
}

/// What a stretch of the wave is good for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionKind {
    /// An open wall: room to carve.
    Wall,
    /// A tall, steep peak whose lip kicks: the place to launch from.
    Bowl,
    /// A hollow, fast stretch whose lip throws over: tube time, if the yeti has the pace.
    Barrel,
}

impl SectionKind {
    pub fn name(self) -> &'static str {
        match self {
            SectionKind::Wall => "Wall",
            SectionKind::Bowl => "Bowl",
            SectionKind::Barrel => "Barrel",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub kind: SectionKind,
    pub x0: f32,
    pub x1: f32,
}

/// One wave: a fixed run of sections, peeling left to right.
#[derive(Clone, Debug)]
pub struct Wave {
    /// Face length from trough to lip on an open wall, metres along the face.
    pub face: f32,
    pub sections: Vec<Section>,
    pub length: f32,
}

/// Metres over which one section blends into the next.
const SECTION_BLEND: f32 = 12.0;

impl Wave {
    /// A wave of `face` metres (trough to lip) with a seeded run of sections. It always opens
    /// on a wall, has at least one bowl and one barrel, never repeats a kind back to back, and
    /// ends on a bowl so there is always a last section to finish on.
    pub fn generate(rng: &mut Rng, face: f32) -> Self {
        let mut sections = vec![Section {
            kind: SectionKind::Wall,
            x0: 0.0,
            x1: rng.range_f32(52.0, 64.0),
        }];
        let mut barrels = 0;
        let target = rng.range_f32(430.0, 470.0);
        loop {
            let last = *sections.last().expect("starts with a wall");
            if last.x1 >= target {
                break;
            }
            let roll = rng.next_f32();
            let mut kind = match last.kind {
                SectionKind::Wall if roll < 0.6 => SectionKind::Barrel,
                SectionKind::Wall => SectionKind::Bowl,
                SectionKind::Bowl if roll < 0.5 => SectionKind::Barrel,
                SectionKind::Barrel if roll < 0.35 => SectionKind::Bowl,
                _ => SectionKind::Wall,
            };
            if kind == SectionKind::Barrel && barrels >= 2 {
                kind = if last.kind == SectionKind::Wall {
                    SectionKind::Bowl
                } else {
                    SectionKind::Wall
                };
            }
            // The last slot before the finishing bowl must leave a barrel behind it.
            if barrels == 0 && last.x1 > target - 150.0 && last.kind != SectionKind::Barrel {
                kind = SectionKind::Barrel;
            }
            let len = match kind {
                SectionKind::Wall => rng.range_f32(55.0, 85.0),
                SectionKind::Bowl => rng.range_f32(38.0, 48.0),
                SectionKind::Barrel => rng.range_f32(70.0, 100.0),
            };
            if kind == SectionKind::Barrel {
                barrels += 1;
            }
            sections.push(Section {
                kind,
                x0: last.x1,
                x1: last.x1 + len,
            });
        }
        let last = *sections.last().expect("starts with a wall");
        let mut x = last.x1;
        if last.kind == SectionKind::Bowl {
            let len = rng.range_f32(40.0, 55.0);
            sections.push(Section {
                kind: SectionKind::Wall,
                x0: x,
                x1: x + len,
            });
            x += len;
        }
        let len = rng.range_f32(40.0, 48.0);
        sections.push(Section {
            kind: SectionKind::Bowl,
            x0: x,
            x1: x + len,
        });
        Self {
            face,
            sections,
            length: x + len,
        }
    }

    pub fn section_at(&self, x: f32) -> Section {
        let last = *self.sections.last().expect("a wave has sections");
        self.sections.iter().copied().find(|s| x < s.x1).unwrap_or(Section {
            kind: SectionKind::Wall,
            x0: last.x1,
            x1: f32::INFINITY,
        })
    }

    /// How much of `kind` there is at `x`, 0..=1: sections ease in and out over
    /// [`SECTION_BLEND`] metres.
    pub fn amount(&self, kind: SectionKind, x: f32) -> f32 {
        let s = self.section_at(x);
        if s.kind != kind || x < s.x0 {
            return 0.0;
        }
        smoothstep(s.x0, s.x0 + SECTION_BLEND, x) * (1.0 - smoothstep(s.x1 - SECTION_BLEND, s.x1, x))
    }

    /// Face length at `x` with the curl far behind: bowls stand taller, and the wave runs out
    /// past its end.
    pub fn face_at(&self, x: f32) -> f32 {
        let shape = 1.0 + 0.24 * self.amount(SectionKind::Bowl, x) + 0.06 * self.amount(SectionKind::Barrel, x);
        let run_out = 1.0 - 0.75 * smoothstep(self.length - 6.0, self.length + 45.0, x);
        self.face * shape * run_out
    }

    /// Speed of the curl when it is at `x`, m/s. Bigger waves peel a little faster.
    pub fn peel_at(&self, x: f32) -> f32 {
        let base = PEEL_WALL
            + (PEEL_BOWL - PEEL_WALL) * self.amount(SectionKind::Bowl, x)
            + (PEEL_BARREL - PEEL_WALL) * self.amount(SectionKind::Barrel, x);
        base * (0.86 + 0.14 * self.face / REFERENCE_FACE)
    }
}

/// How far the wave has stood up `gap` metres ahead of the curl, 0.5..=1.
pub fn shoulder(gap: f32) -> f32 {
    1.0 - 0.5 * smoothstep(SHOULDER_START, SHOULDER_END, gap)
}

/// The three penguins, and the one thing each of them scores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judge {
    /// Turns: how hard, how high and how close to the curl.
    Rip,
    /// Airs: height and spins, landed.
    Loft,
    /// Commitment: time in the tube and in the pocket.
    Deep,
}

impl Judge {
    pub const ALL: [Judge; 3] = [Judge::Rip, Judge::Loft, Judge::Deep];

    pub fn name(self) -> &'static str {
        match self {
            Judge::Rip => "Rip",
            Judge::Loft => "Loft",
            Judge::Deep => "Deep",
        }
    }

    pub fn wants(self) -> &'static str {
        match self {
            Judge::Rip => "turns",
            Judge::Loft => "airs",
            Judge::Deep => "tube",
        }
    }
}

/// The judges' cards for one wave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    /// [`Judge::ALL`] order, 0..10 each.
    pub judges: [f32; 3],
    pub fell: bool,
    /// The wave's score in tenths of a point, 0..=100.
    pub tenths: u32,
}

impl Card {
    fn new(judges: [f32; 3], fell: bool) -> Self {
        let mean = judges.iter().sum::<f32>() / 3.0;
        let score = (mean - if fell { FALL_PENALTY } else { 0.0 }).max(0.0);
        Self {
            judges,
            fell,
            tenths: (score * 10.0).round() as u32,
        }
    }
}

/// The best [`COUNTING_WAVES`] of `cards`, in tenths.
pub fn heat_total(cards: &[Card]) -> u32 {
    let mut scores: Vec<u32> = cards.iter().map(|c| c.tenths).collect();
    scores.sort_unstable_by(|a, b| b.cmp(a));
    scores.iter().take(COUNTING_WAVES).sum()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnKind {
    Carve,
    Snap,
    OffTheLip,
}

impl TurnKind {
    pub fn name(self) -> &'static str {
        match self {
            TurnKind::Carve => "Carve",
            TurnKind::Snap => "Snap",
            TurnKind::OffTheLip => "Off the lip",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wipeout {
    /// The curl ran the yeti down.
    Caught,
    /// Came down still spinning.
    UnderRotated,
    /// Came down behind the curl.
    LandedInFoam,
}

impl Wipeout {
    pub fn name(self) -> &'static str {
        match self {
            Wipeout::Caught => "Caught by the curl",
            Wipeout::UnderRotated => "Landed mid-spin",
            Wipeout::LandedInFoam => "Landed in the foam",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Waiting for the first press.
    Ready,
    Riding,
    /// Wiped out and tumbling; the cards follow.
    Tumble,
    /// Cards up between waves; a press paddles into the next one.
    Lineup,
    Done,
}

/// Airborne state. `y` is height above the lip.
#[derive(Clone, Copy, Debug)]
pub struct Air {
    pub y: f32,
    pub vy: f32,
    pub vx: f32,
    pub apex: f32,
    pub time: f32,
    /// Full spins asked for so far.
    pub queued: u32,
    /// Radians spun so far.
    pub spun: f32,
    pub launch_speed: f32,
}

impl Air {
    /// Seconds until the yeti is back down at the lip.
    pub fn time_left(&self) -> f32 {
        let disc = (self.vy * self.vy + 2.0 * AIR_GRAVITY * self.y.max(0.0)).sqrt();
        ((self.vy + disc) / AIR_GRAVITY).max(0.0)
    }

    /// Seconds the spins asked for still need.
    pub fn spin_left(&self) -> f32 {
        (self.queued as f32 * TAU - self.spun).max(0.0) / TAU * SPIN_TIME
    }
}

#[derive(Clone, Copy, Debug)]
pub enum SurfEvent {
    /// Dropped in on wave `wave` (0-based).
    DropIn {
        wave: usize,
    },
    /// Turned up off the bottom at `speed`.
    BottomTurn {
        speed: f32,
    },
    /// Turned back down from `height` (share of the face). `gain` is what Rip's score rose by.
    TopTurn {
        kind: TurnKind,
        height: f32,
        gain: f32,
    },
    Launch {
        speed: f32,
        air_time: f32,
    },
    /// Committed to spin number `count` of this air.
    SpinQueued {
        count: u32,
    },
    /// Landed. `gain` is what Loft's score rose by.
    Landed {
        spins: u32,
        apex: f32,
        sketchy: bool,
        gain: f32,
    },
    TubeEnter,
    /// Came out of the tube after `seconds`. `gain` is what Deep's score rose by in there.
    TubeExit {
        seconds: f32,
        gain: f32,
    },
    Wipeout {
        cause: Wipeout,
    },
    /// The wave is over (ridden out, or the tumble has ended) and the cards are up.
    Scored {
        wave: usize,
        card: Card,
        completed: bool,
    },
    HeatOver {
        total: u32,
    },
}

/// Everything about the wave being ridden.
#[derive(Clone, Debug)]
pub struct Ride {
    /// Distance along the wave, m.
    pub x: f32,
    /// Distance up the face from the trough, m (negative on the flat water in front).
    pub u: f32,
    pub speed: f32,
    /// Direction of travel on the face, radians up from "along the wave".
    pub heading: f32,
    /// Lean rate, rad/s.
    pub turn: f32,
    pub curl_x: f32,
    pub time: f32,
    pub air: Option<Air>,
    pub in_tube: bool,
    /// Seconds in the tube this visit, and Deep's score when it began.
    pub tube_stint: f32,
    tube_from: f32,
    /// Judged work so far, per [`Judge::ALL`].
    pub sums: [f32; 3],
    /// Lowest point (share of the face) since the last scored turn, and the speed there.
    low: f32,
    low_speed: f32,
    climbing: bool,
    /// Airs landed on this wave by spin count.
    landed: [u32; MAX_SPINS as usize + 1],
    pub fell: Option<Wipeout>,
}

impl Ride {
    fn new(wave: &Wave) -> Self {
        let x = DROP_IN_GAP;
        Self {
            x,
            u: 0.9 * wave.face_at(x),
            speed: 12.0,
            heading: -0.9,
            turn: 0.0,
            curl_x: 0.0,
            time: 0.0,
            air: None,
            in_tube: false,
            tube_stint: 0.0,
            tube_from: 0.0,
            sums: [0.0; 3],
            low: 0.9,
            low_speed: 12.0,
            climbing: false,
            landed: [0; MAX_SPINS as usize + 1],
            fell: None,
        }
    }

    /// Metres between the yeti and the curl behind it.
    pub fn gap(&self) -> f32 {
        self.x - self.curl_x
    }

    pub fn scores(&self) -> [f32; 3] {
        [
            judge(self.sums[0], RIP_SCALE),
            judge(self.sums[1], LOFT_SCALE),
            judge(self.sums[2], DEEP_SCALE),
        ]
    }
}

/// Heat statistics for the results card.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub turns: u32,
    pub off_the_lips: u32,
    pub airs: u32,
    pub most_spins: u32,
    pub highest_air: f32,
    pub tube_seconds: f32,
    pub longest_tube: f32,
    pub top_speed: f32,
    pub wipeouts: u32,
}

#[derive(Clone, Debug)]
pub struct SurfSim {
    pub phase: Phase,
    pub waves: Vec<Wave>,
    /// The wave being ridden, or about to be.
    pub wave: usize,
    pub ride: Ride,
    pub cards: Vec<Card>,
    /// The button is down.
    pub hold: bool,
    /// Seconds in the current [`Phase::Tumble`] or [`Phase::Lineup`].
    pub phase_time: f32,
    pub stats: Stats,
    events: Vec<SurfEvent>,
}

impl Default for SurfSim {
    fn default() -> Self {
        Self::new()
    }
}

impl SurfSim {
    pub fn new() -> Self {
        Self::with_seed(DEFAULT_SEED)
    }

    /// A heat of three waves: a small one, a middling one and a set wave, in a seeded order.
    pub fn with_seed(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let mut faces = [7.6, 8.5, 9.4];
        for i in (1..faces.len()).rev() {
            let j = (rng.next_f32() * (i + 1) as f32) as usize;
            faces.swap(i, j.min(i));
        }
        let waves: Vec<Wave> = faces.iter().map(|&f| Wave::generate(&mut rng, f)).collect();
        let ride = Ride::new(&waves[0]);
        Self {
            phase: Phase::Ready,
            waves,
            wave: 0,
            ride,
            cards: Vec::with_capacity(WAVES_PER_HEAT),
            hold: false,
            phase_time: 0.0,
            stats: Stats::default(),
            events: Vec::new(),
        }
    }

    pub fn drain_events(&mut self) -> Vec<SurfEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn current_wave(&self) -> &Wave {
        &self.waves[self.wave]
    }

    pub fn riding(&self) -> bool {
        self.phase == Phase::Riding
    }

    pub fn in_air(&self) -> bool {
        self.riding() && self.ride.air.is_some()
    }

    /// Heat total so far, tenths.
    pub fn total(&self) -> u32 {
        heat_total(&self.cards)
    }

    /// Face length (trough to lip) at `x` right now: the wave's own shape, flattened where the
    /// curl is still far away.
    pub fn face_at(&self, x: f32) -> f32 {
        self.current_wave().face_at(x) * shoulder(x - self.ride.curl_x)
    }

    /// Speed of the curl right now, m/s: the wave's own pace where the curl is, eased in over
    /// the first seconds of the ride.
    pub fn peel(&self) -> f32 {
        let ease = PEEL_START.0 + (1.0 - PEEL_START.0) * smoothstep(0.0, PEEL_START.1, self.ride.time);
        self.current_wave().peel_at(self.ride.curl_x) * ease
    }

    /// How far over the lip has thrown at `x`, 0..=1: only in barrels, only just ahead of the
    /// curl.
    pub fn lip_throw(&self, x: f32) -> f32 {
        let gap = x - self.ride.curl_x;
        if gap < 0.0 {
            return 0.0;
        }
        self.current_wave().amount(SectionKind::Barrel, x) * (1.0 - gap / TUBE_LENGTH).clamp(0.0, 1.0)
    }

    /// Whether the lip has thrown over at `x`, making a roof.
    pub fn covered(&self, x: f32) -> bool {
        let gap = x - self.ride.curl_x;
        (0.0..TUBE_LENGTH).contains(&gap) && self.current_wave().amount(SectionKind::Barrel, x) > 0.5
    }

    /// How deep in the tube the yeti is: 0 outside it or at its mouth, 1 right at the curl.
    pub fn tube_depth(&self) -> f32 {
        let r = &self.ride;
        let share = r.u / self.face_at(r.x).max(0.1);
        if r.air.is_some() || !self.covered(r.x) || !(TUBE_BAND.0..=TUBE_BAND.1).contains(&share) {
            return 0.0;
        }
        (1.0 - r.gap() / TUBE_LENGTH).clamp(0.0, 1.0)
    }

    /// The yeti's height on the face as a share of trough-to-lip (0 on the flats, 1 at the lip).
    pub fn face_share(&self) -> f32 {
        (self.ride.u / self.face_at(self.ride.x).max(0.1)).clamp(0.0, 1.0)
    }

    /// The live scores of the three judges for this wave, [`Judge::ALL`] order.
    pub fn judges(&self) -> [f32; 3] {
        self.ride.scores()
    }

    /// The button goes down. Before a wave it drops in; on the face it leans up the wave; in
    /// the air it commits to one more spin.
    pub fn press(&mut self) {
        if self.hold {
            return;
        }
        self.hold = true;
        match self.phase {
            Phase::Ready => self.drop_in(),
            Phase::Lineup if self.phase_time >= LINEUP_MIN => {
                self.wave += 1;
                self.drop_in();
            }
            Phase::Riding => {
                if let Some(air) = &mut self.ride.air
                    && air.queued < MAX_SPINS
                {
                    air.queued += 1;
                    self.events.push(SurfEvent::SpinQueued { count: air.queued });
                }
            }
            _ => {}
        }
    }

    pub fn release(&mut self) {
        self.hold = false;
    }

    pub fn set_hold(&mut self, held: bool) {
        if held { self.press() } else { self.release() }
    }

    fn drop_in(&mut self) {
        self.ride = Ride::new(&self.waves[self.wave]);
        self.phase = Phase::Riding;
        self.phase_time = 0.0;
        self.events.push(SurfEvent::DropIn { wave: self.wave });
    }

    pub fn step(&mut self, dt: f32) {
        match self.phase {
            Phase::Ready | Phase::Done => {}
            Phase::Lineup => self.phase_time += dt,
            Phase::Tumble => {
                self.phase_time += dt;
                // The wave rolls on over the yeti.
                self.ride.curl_x += self.current_wave().peel_at(self.ride.curl_x) * dt;
                if self.phase_time >= TUMBLE_TIME {
                    self.score_wave(false);
                }
            }
            Phase::Riding => {
                self.ride.time += dt;
                self.ride.curl_x += self.peel() * dt;
                if self.ride.air.is_some() {
                    self.step_air(dt);
                } else {
                    self.step_face(dt);
                }
            }
        }
    }

    fn step_face(&mut self, dt: f32) {
        let hold = self.hold;
        let face = self.face_at(self.ride.x).max(0.1);
        let depth = self.tube_depth();
        let power = shoulder(self.ride.gap()).powf(1.5) * face / self.current_wave().face_at(self.ride.x).max(0.1);
        let r = &mut self.ride;

        // Lean.
        let stalled = r.speed < STALL_SPEED && r.heading > 0.0;
        let target = if stalled {
            -1.5 * TURN_DOWN
        } else if hold {
            TURN_UP
        } else {
            -TURN_DOWN
        };
        r.turn += (target - r.turn) * (1.0 - (-TURN_RESPONSE * dt).exp());
        let before = r.heading;
        r.heading += r.turn * dt;
        if r.heading >= HEADING_MAX || r.heading <= HEADING_MIN {
            r.heading = r.heading.clamp(HEADING_MIN, HEADING_MAX);
            r.turn = 0.0;
        }

        // Speed: gravity and the wave's push on the face, nothing but drag on the flats.
        let share = (r.u / face).clamp(0.0, 1.0);
        let mut accel = if r.u < 0.0 {
            -FLAT_DRAG * (r.speed - FLAT_SPEED).max(0.0)
        } else {
            let push = THRUST_LOW
                + (THRUST_HIGH - THRUST_LOW) * share
                + THRUST_RAIL * r.heading.sin().abs()
                + TUBE_PUSH * depth
                + TUBE_WALL * depth.powi(4);
            -FACE_GRAVITY * r.heading.sin() + push * power
        };
        if r.u >= 0.0 || r.speed > FLAT_SPEED {
            accel -= DRAG * r.speed * r.speed + TURN_DRAG * r.turn.abs();
        }
        r.speed = (r.speed + accel * dt).clamp(MIN_SPEED, MAX_SPEED);
        r.x += r.speed * r.heading.cos() * dt;
        r.u += r.speed * r.heading.sin() * dt;
        if r.u < -FLAT_DEPTH {
            r.u = -FLAT_DEPTH;
            r.heading = r.heading.max(0.0);
            r.turn = r.turn.max(0.0);
        }
        self.stats.top_speed = self.stats.top_speed.max(r.speed);

        // The lip: a roof in the tube, a launch with enough speed, a stall without.
        let face = self.face_at(self.ride.x).max(0.1);
        let covered = self.covered(self.ride.x);
        let bowl = self.current_wave().amount(SectionKind::Bowl, self.ride.x);
        let r = &mut self.ride;
        let ceiling = if covered { TUBE_ROOF * face } else { face };
        if r.u >= ceiling {
            let up = r.speed * r.heading.sin();
            if !covered && r.heading >= LAUNCH_HEADING && up >= LAUNCH_MIN {
                let vy = up * LAUNCH_LIFT * (1.0 + BOWL_KICK * bowl);
                let air = Air {
                    y: 0.0,
                    vy,
                    vx: r.speed * r.heading.cos(),
                    apex: 0.0,
                    time: 0.0,
                    queued: 0,
                    spun: 0.0,
                    launch_speed: r.speed,
                };
                r.u = face;
                r.climbing = false;
                self.events.push(SurfEvent::Launch {
                    speed: r.speed,
                    air_time: air.time_left(),
                });
                r.air = Some(air);
                self.leave_tube();
                return;
            }
            // Too gentle to leave: slide along the top.
            r.u = ceiling;
            if r.heading > 0.0 {
                r.speed *= 1.0 - 0.06 * r.heading.sin();
                r.heading = 0.0;
                r.turn = r.turn.min(0.0);
            }
        }

        // Turns are read off the line: a bottom turn where it starts to climb, a top turn
        // where it starts to fall.
        let share = (r.u / face).clamp(0.0, 1.0);
        if share < r.low {
            r.low = share;
            r.low_speed = r.speed;
        }
        if before <= 0.0 && r.heading > 0.0 {
            if !r.climbing && share < 0.5 {
                self.events.push(SurfEvent::BottomTurn { speed: r.speed });
            }
            r.climbing = true;
        } else if before > 0.0 && r.heading <= 0.0 && r.climbing {
            r.climbing = false;
            let span = share - r.low;
            if share >= 0.55 && span >= 0.35 {
                let lip = ((share - 0.55) / 0.4).clamp(0.0, 1.0);
                let sweep = 0.45 + 0.55 * ((span - 0.35) / 0.45).clamp(0.0, 1.0);
                let pace = (r.low_speed / 16.0).clamp(0.6, 1.25);
                let critical = 1.3 - 0.7 * ((r.gap() - POCKET) / 30.0).clamp(0.0, 1.0);
                let before_score = judge(r.sums[0], RIP_SCALE);
                r.sums[0] += (0.25 + 0.75 * lip * lip) * sweep * pace * critical;
                let kind = if share >= 0.9 {
                    TurnKind::OffTheLip
                } else if share >= 0.75 {
                    TurnKind::Snap
                } else {
                    TurnKind::Carve
                };
                self.stats.turns += 1;
                if kind == TurnKind::OffTheLip {
                    self.stats.off_the_lips += 1;
                }
                self.events.push(SurfEvent::TopTurn {
                    kind,
                    height: share,
                    gain: judge(r.sums[0], RIP_SCALE) - before_score,
                });
                r.low = share;
                r.low_speed = r.speed;
            }
        }

        // Commitment: the tube, and the pocket around it.
        let r = &mut self.ride;
        let gap = r.gap();
        if gap < -CATCH_SLACK {
            self.wipe_out(Wipeout::Caught);
            return;
        }
        let in_tube = covered && (TUBE_BAND.0..=TUBE_BAND.1).contains(&share);
        let depth_now = (1.0 - gap / TUBE_LENGTH).clamp(0.0, 1.0);
        if in_tube {
            if !r.in_tube {
                r.in_tube = true;
                r.tube_stint = 0.0;
                r.tube_from = judge(r.sums[2], DEEP_SCALE);
                self.events.push(SurfEvent::TubeEnter);
            }
            r.tube_stint += dt;
            r.sums[2] += (TUBE_RATE.0 + (TUBE_RATE.1 - TUBE_RATE.0) * depth_now) * dt;
            self.stats.tube_seconds += dt;
        } else {
            if gap < POCKET && share > 0.15 {
                r.sums[2] += POCKET_RATE * dt;
            }
            self.leave_tube();
        }

        if self.ride.x >= self.current_wave().length {
            self.leave_tube();
            self.score_wave(true);
        }
    }

    fn leave_tube(&mut self) {
        let r = &mut self.ride;
        if !r.in_tube {
            return;
        }
        r.in_tube = false;
        self.stats.longest_tube = self.stats.longest_tube.max(r.tube_stint);
        self.events.push(SurfEvent::TubeExit {
            seconds: r.tube_stint,
            gain: judge(r.sums[2], DEEP_SCALE) - r.tube_from,
        });
    }

    fn step_air(&mut self, dt: f32) {
        let length = self.current_wave().length;
        let r = &mut self.ride;
        let Some(air) = &mut r.air else { return };
        air.time += dt;
        air.y += air.vy * dt;
        air.vy -= AIR_GRAVITY * dt;
        air.apex = air.apex.max(air.y);
        r.x += air.vx * dt;
        air.spun = (air.spun + TAU / SPIN_TIME * dt).min(air.queued as f32 * TAU);
        if air.y > 0.0 || air.vy >= 0.0 {
            return;
        }

        let air = *air;
        r.air = None;
        let unfinished = air.queued as f32 * TAU - air.spun;
        if unfinished > SKETCHY_SPIN {
            self.wipe_out(Wipeout::UnderRotated);
            return;
        }
        if r.gap() < 0.0 && r.x < length {
            self.wipe_out(Wipeout::LandedInFoam);
            return;
        }
        let sketchy = unfinished > 0.05;
        let spins = air.queued.min(MAX_SPINS) as usize;
        let height = 0.6 * (air.apex / 5.0).min(1.2);
        let mut value = SPIN_VALUE[spins] + height * if spins == 0 { 0.5 } else { 1.0 };
        value *= REPEAT_AIR.powi(r.landed[spins] as i32);
        if sketchy {
            value *= 0.6;
        }
        r.landed[spins] += 1;
        let before = judge(r.sums[1], LOFT_SCALE);
        r.sums[1] += value;
        let gain = judge(r.sums[1], LOFT_SCALE) - before;

        let face = self.face_at(self.ride.x);
        let r = &mut self.ride;
        r.u = 0.93 * face;
        r.heading = LAND_HEADING;
        r.turn = 0.0;
        r.speed = (air.launch_speed * if sketchy { 0.7 } else { 0.95 } + 0.8 * spins as f32).clamp(9.0, MAX_SPEED);
        r.low = 0.93;
        r.low_speed = r.speed;
        r.climbing = false;
        self.stats.airs += 1;
        self.stats.most_spins = self.stats.most_spins.max(spins as u32);
        self.stats.highest_air = self.stats.highest_air.max(air.apex);
        self.events.push(SurfEvent::Landed {
            spins: spins as u32,
            apex: air.apex,
            sketchy,
            gain,
        });
    }

    fn wipe_out(&mut self, cause: Wipeout) {
        self.leave_tube();
        self.ride.fell = Some(cause);
        self.ride.air = None;
        self.stats.wipeouts += 1;
        self.phase = Phase::Tumble;
        self.phase_time = 0.0;
        self.events.push(SurfEvent::Wipeout { cause });
    }

    fn score_wave(&mut self, completed: bool) {
        let card = Card::new(self.ride.scores(), self.ride.fell.is_some());
        self.cards.push(card);
        self.events.push(SurfEvent::Scored {
            wave: self.wave,
            card,
            completed,
        });
        self.phase_time = 0.0;
        if self.cards.len() >= WAVES_PER_HEAT {
            self.phase = Phase::Done;
            self.events.push(SurfEvent::HeatOver { total: self.total() });
        } else {
            self.phase = Phase::Lineup;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn riding() -> SurfSim {
        let mut sim = SurfSim::new();
        sim.press();
        sim.release();
        assert_eq!(sim.phase, Phase::Riding);
        sim.drain_events();
        sim
    }

    /// Step with `hold` deciding the button until `until` says stop or the ride ends.
    fn run(sim: &mut SurfSim, mut hold: impl FnMut(&SurfSim) -> bool, mut until: impl FnMut(&SurfSim) -> bool) {
        for _ in 0..(90.0 / DT) as usize {
            if !sim.riding() || until(sim) {
                return;
            }
            let h = hold(sim);
            sim.set_hold(h);
            sim.step(DT);
        }
        panic!("ride never ended");
    }

    /// Hold a line at `share` of the face by feathering the button.
    fn trim(share: f32) -> impl FnMut(&SurfSim) -> bool {
        move |sim| sim.ride.heading < ((share - sim.face_share()) * 3.0).clamp(-0.6, 0.6)
    }

    #[test]
    fn nothing_moves_before_the_first_press() {
        let mut sim = SurfSim::new();
        let x = sim.ride.x;
        for _ in 0..240 {
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Ready);
        assert_eq!(sim.ride.x, x);
        assert_eq!(sim.ride.curl_x, 0.0);
    }

    #[test]
    fn every_wave_opens_on_a_wall_ends_on_a_bowl_and_has_a_barrel() {
        for seed in 1..=200 {
            let sim = SurfSim::with_seed(seed);
            assert_eq!(sim.waves.len(), WAVES_PER_HEAT);
            let mut faces: Vec<f32> = sim.waves.iter().map(|w| w.face).collect();
            faces.sort_by(f32::total_cmp);
            assert_eq!(faces, [7.6, 8.5, 9.4]);
            for w in &sim.waves {
                assert_eq!(w.sections[0].kind, SectionKind::Wall);
                assert_eq!(w.sections.last().unwrap().kind, SectionKind::Bowl);
                let barrels = w.sections.iter().filter(|s| s.kind == SectionKind::Barrel).count();
                assert!((1..=2).contains(&barrels), "seed {seed}: {barrels} barrels");
                assert!((430.0..640.0).contains(&w.length), "seed {seed}: length {}", w.length);
                for pair in w.sections.windows(2) {
                    assert_ne!(pair[0].kind, pair[1].kind, "seed {seed}");
                    assert_eq!(pair[0].x1, pair[1].x0);
                }
            }
        }
    }

    #[test]
    fn hands_off_drops_to_the_flats_and_is_run_down_by_the_curl() {
        let mut sim = riding();
        run(&mut sim, |_| false, |_| false);
        assert_eq!(sim.phase, Phase::Tumble);
        assert_eq!(sim.ride.fell, Some(Wipeout::Caught));
        assert!(sim.ride.time < 12.0, "took {:.1} s", sim.ride.time);
        assert!(sim.ride.u < 0.0, "ended on the face at {:.1}", sim.ride.u);
    }

    #[test]
    fn a_high_line_is_faster_than_a_low_one() {
        let speed_at = |share: f32| {
            let mut sim = riding();
            run(&mut sim, trim(share), |s| s.ride.time > 6.0);
            assert!(sim.riding(), "trimming at {share} fell");
            assert!((sim.face_share() - share).abs() < 0.12, "at {}", sim.face_share());
            sim.ride.speed
        };
        let (low, high) = (speed_at(0.3), speed_at(0.8));
        assert!(high > low + 3.0, "low {low:.1}, high {high:.1}");
        // A high line outruns the curl; that is what makes room for everything else.
        assert!(high > PEEL_WALL + 3.0, "high line {high:.1}");
    }

    #[test]
    fn the_wave_flattens_out_far_ahead_of_the_curl() {
        assert_eq!(shoulder(SHOULDER_START - 1.0), 1.0);
        assert!(shoulder(SHOULDER_END) < 0.55);
        let sim = riding();
        let x = sim.ride.curl_x;
        assert!(sim.face_at(x + SHOULDER_END) < 0.6 * sim.face_at(x + 10.0));
        // Out there the wave has little push: a high line no longer outruns the curl for ever.
        let mut sim = riding();
        run(&mut sim, trim(0.8), |s| s.ride.time > 12.0);
        assert!(sim.riding());
        assert!(sim.ride.gap() < SHOULDER_END, "ran {:.0} m ahead", sim.ride.gap());
    }

    /// One S-turn: climb with the button held until `top` of the face, then let go.
    fn s_turn(sim: &mut SurfSim, top: f32) -> Option<(TurnKind, f32, f32)> {
        // Bottom out first.
        run(sim, |_| false, |s| s.face_share() < 0.12);
        run(sim, |_| true, |s| s.face_share() >= top || s.in_air());
        let mut found = None;
        for _ in 0..240 {
            sim.release();
            sim.step(DT);
            for e in sim.drain_events() {
                if let SurfEvent::TopTurn { kind, height, gain } = e {
                    found = Some((kind, height, gain));
                }
            }
            if found.is_some() {
                break;
            }
        }
        found
    }

    #[test]
    fn the_higher_a_turn_comes_off_the_face_the_more_rip_likes_it() {
        let mut gains = Vec::new();
        for top in [0.3, 0.5, 0.72] {
            let mut sim = riding();
            let (kind, height, gain) = s_turn(&mut sim, top).unwrap_or_else(|| panic!("no turn from {top}"));
            assert!(height > top, "turned at {height:.2} from {top}");
            gains.push((kind, gain));
        }
        assert!(gains[0].1 < gains[1].1 && gains[1].1 < gains[2].1, "{gains:?}");
        assert_ne!(gains[0].0, TurnKind::OffTheLip);
        assert_eq!(gains[2].0, TurnKind::OffTheLip);
    }

    #[test]
    fn feathering_a_line_is_not_a_turn() {
        let mut sim = riding();
        let mut turns = 0;
        for _ in 0..(8.0 / DT) as usize {
            let h = trim(0.7)(&sim);
            sim.set_hold(h);
            sim.step(DT);
            turns += sim
                .drain_events()
                .iter()
                .filter(|e| matches!(e, SurfEvent::TopTurn { .. }))
                .count();
        }
        assert!(sim.riding());
        // The drop-in and first climb may count as one; holding the line afterwards does not.
        assert!(turns <= 1, "{turns} turns from trimming");
        assert!(sim.judges()[0] < 2.0);
    }

    /// Ride low for speed, then hold through the lip. Returns the launch's air time.
    fn launch(sim: &mut SurfSim) -> f32 {
        run(sim, trim(0.75), |s| s.ride.time > 3.0);
        run(sim, |_| false, |s| s.face_share() < 0.15);
        run(sim, |_| true, |s| s.in_air());
        assert!(sim.in_air(), "never left the lip");
        sim.ride.air.unwrap().time_left()
    }

    #[test]
    fn an_air_lands_what_it_has_time_for_and_wipes_out_on_what_it_has_not() {
        let mut sim = riding();
        let air_time = launch(&mut sim);
        assert!(air_time > SPIN_TIME + 0.1, "air time {air_time:.2}");
        // One spin: let go, press once.
        sim.release();
        sim.press();
        sim.release();
        run(&mut sim, |_| false, |s| !s.in_air());
        let landed = sim.drain_events().into_iter().find_map(|e| match e {
            SurfEvent::Landed { spins, gain, .. } => Some((spins, gain)),
            _ => None,
        });
        let (spins, gain) = landed.expect("landed");
        assert_eq!(spins, 1);
        assert!(gain > 2.0, "a 360 moved Loft by {gain:.2}");
        assert!(sim.riding());

        // Three spins do not fit in that much air.
        let mut sim = riding();
        let air_time = launch(&mut sim);
        assert!(air_time < 3.0 * SPIN_TIME - 0.2, "air time {air_time:.2}");
        for _ in 0..3 {
            sim.release();
            sim.press();
        }
        sim.release();
        run(&mut sim, |_| false, |s| !s.in_air());
        assert_eq!(sim.ride.fell, Some(Wipeout::UnderRotated));
    }

    #[test]
    fn holding_the_button_from_the_face_into_the_air_does_not_spin() {
        let mut sim = riding();
        launch(&mut sim);
        assert!(sim.hold);
        run(&mut sim, |_| true, |s| !s.in_air());
        let spins = sim.drain_events().into_iter().find_map(|e| match e {
            SurfEvent::Landed { spins, .. } => Some(spins),
            _ => None,
        });
        assert_eq!(spins, Some(0));
    }

    #[test]
    fn the_same_air_twice_is_worth_less_the_second_time() {
        let mut sim = riding();
        let mut gains = Vec::new();
        while gains.len() < 2 && sim.riding() {
            run(&mut sim, trim(0.8), |s| {
                s.ride.gap() > 30.0 && s.current_wave().amount(SectionKind::Barrel, s.ride.x) == 0.0
            });
            run(&mut sim, |_| false, |s| s.face_share() < 0.15);
            run(&mut sim, |_| true, |s| s.in_air());
            if !sim.in_air() {
                continue;
            }
            sim.release();
            sim.press();
            sim.release();
            run(&mut sim, |_| false, |s| !s.in_air());
            for e in sim.drain_events() {
                if let SurfEvent::Landed { spins: 1, .. } = e {
                    gains.push(sim.ride.sums[1]);
                }
            }
        }
        assert_eq!(gains.len(), 2, "landed {} spins", gains.len());
        let (first, second) = (gains[0], gains[1] - gains[0]);
        assert!(second < first * 0.75, "first {first:.2}, second {second:.2}");
    }

    #[test]
    fn tube_time_only_counts_under_a_thrown_lip() {
        use crate::controls::{Style, Surfer};
        let mut sim = riding();
        let mut surfer = Surfer::new(Style::Complete);
        while sim.riding() {
            let (before, covered) = (sim.stats.tube_seconds, sim.covered(sim.ride.x));
            let hold = surfer.decide(&sim);
            sim.set_hold(hold);
            sim.step(DT);
            if sim.stats.tube_seconds > before {
                assert!(
                    covered || sim.covered(sim.ride.x),
                    "tube time in the open at {:.0} m",
                    sim.ride.x
                );
                assert!(!sim.in_air());
            }
        }
        assert!(sim.ride.fell.is_none(), "{:?}", sim.ride.fell);
        assert!(sim.stats.tube_seconds > 1.5, "tube {:.1} s", sim.stats.tube_seconds);
        assert!(sim.judges()[2] > 2.0);
    }

    #[test]
    fn the_thrown_lip_is_a_roof() {
        let mut sim = riding();
        let barrel = *sim
            .current_wave()
            .sections
            .iter()
            .find(|s| s.kind == SectionKind::Barrel)
            .expect("a barrel");
        let hug = |s: &SurfSim| trim(if s.ride.gap() < 4.5 { 0.85 } else { 0.35 })(s);
        run(&mut sim, hug, |s| s.ride.in_tube && s.ride.curl_x > barrel.x0 + 20.0);
        assert!(sim.ride.in_tube);
        // Holding the button under the lip presses against the roof instead of launching.
        for _ in 0..60 {
            sim.set_hold(true);
            sim.step(DT);
            assert!(!sim.in_air());
            assert!(sim.face_share() <= TUBE_ROOF + 0.01);
        }
    }

    #[test]
    fn judges_have_diminishing_returns_and_never_reach_ten() {
        let mut last = 0.0;
        let mut last_step = f32::INFINITY;
        for i in 1..=40 {
            let score = judge(i as f32, RIP_SCALE);
            assert!(score > last && score < 10.0);
            assert!(score - last < last_step);
            last_step = score - last;
            last = score;
        }
        // One judge maxed and two at zero is a poor wave.
        assert!(Card::new([9.9, 0.0, 0.0], false).tenths < 35);
        assert_eq!(Card::new([6.0, 6.0, 6.0], false).tenths, 60);
        assert_eq!(Card::new([6.0, 6.0, 6.0], true).tenths, 50);
        assert_eq!(Card::new([0.5, 0.0, 0.0], true).tenths, 0);
    }

    #[test]
    fn the_heat_counts_the_best_two_waves() {
        let card = |t: f32| Card::new([t, t, t], false);
        assert_eq!(heat_total(&[]), 0);
        assert_eq!(heat_total(&[card(4.0)]), 40);
        assert_eq!(heat_total(&[card(4.0), card(7.5), card(6.0)]), 135);
        assert_eq!(medal_for(MEDAL_TENTHS[0] - 1), Medal::None);
        assert_eq!(medal_for(MEDAL_TENTHS[0]), Medal::Bronze);
        assert_eq!(medal_for(200), Medal::Platinum);
    }

    #[test]
    fn three_waves_make_a_heat_and_a_press_is_needed_between_them() {
        let mut sim = SurfSim::new();
        for wave in 0..WAVES_PER_HEAT {
            sim.press();
            sim.release();
            assert_eq!((sim.phase, sim.wave), (Phase::Riding, wave));
            run(&mut sim, |_| false, |_| false);
            assert_eq!(sim.phase, Phase::Tumble);
            while sim.phase == Phase::Tumble {
                sim.step(DT);
            }
            assert_eq!(sim.cards.len(), wave + 1);
            if wave + 1 < WAVES_PER_HEAT {
                assert_eq!(sim.phase, Phase::Lineup);
                // Too soon: the press is swallowed so a held thumb cannot skip the cards.
                sim.press();
                sim.release();
                assert_eq!(sim.phase, Phase::Lineup);
                for _ in 0..(LINEUP_MIN / DT) as usize + 2 {
                    sim.step(DT);
                }
            }
        }
        assert_eq!(sim.phase, Phase::Done);
        let events = sim.drain_events();
        assert!(events.iter().any(|e| matches!(e, SurfEvent::HeatOver { .. })));
        sim.press();
        assert_eq!(sim.phase, Phase::Done);
    }
}
