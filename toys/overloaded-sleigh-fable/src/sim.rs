//! Overloaded Sleigh: Fable Edition — a pure-Rust gift-stacking simulation.
//!
//! The world is a 2D plane (x right, y up). Santa's sleigh is a flat deck that rocks about a
//! pivot on a sprung suspension. Gifts dropped from a swinging crane fall in world space and
//! come to rest in the sleigh's *local* frame, where they can skid, slide on a tilted deck,
//! lose their support, topple off edges and cascade into an avalanche.
//!
//! Tilt convention: `tilt > 0` means the +x side of the deck dips down.

use engine::sim::Rng;
use glam::Vec2;

pub const G: f32 = 12.0;
pub const DECK_Y: f32 = 1.3;
pub const DECK_HALF: f32 = 2.5;
pub const MAX_TILT: f32 = 0.5;

const SPRING_K: f32 = 1500.0;
const SLEIGH_INERTIA: f32 = 50.0;
const SUPPORT_TOL: f32 = 0.05;
const MIN_OVERLAP: f32 = 0.02;
const LAND_WINDOW: f32 = 0.4;
const SNOW_Y: f32 = 0.12;
const SACK_MASS: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiftKind {
    Present,
    LongBox,
    TallBox,
    Fruitcake,
    Snowman,
    IceBlock,
    Crate,
    /// Santa's own sack: never comes off the crane, but some nights it is already aboard.
    Sack,
}

#[derive(Clone, Copy, Debug)]
pub struct GiftSpec {
    pub name: &'static str,
    pub w: f32,
    pub h: f32,
    pub mass: f32,
    pub friction: f32,
    /// How strongly gusts push on this gift once it is stacked.
    pub wind_exposure: f32,
    pub value: u32,
}

impl GiftKind {
    pub const ALL: [GiftKind; 8] = [
        GiftKind::Present,
        GiftKind::LongBox,
        GiftKind::TallBox,
        GiftKind::Fruitcake,
        GiftKind::Snowman,
        GiftKind::IceBlock,
        GiftKind::Crate,
        GiftKind::Sack,
    ];

    pub fn spec(self) -> GiftSpec {
        let s = |name, w, h, mass, friction, wind_exposure, value| GiftSpec {
            name,
            w,
            h,
            mass,
            friction,
            wind_exposure,
            value,
        };
        match self {
            GiftKind::Present => s("Present", 0.9, 0.9, 1.0, 0.5, 0.6, 100),
            GiftKind::LongBox => s("Toboggan Box", 1.9, 0.55, 1.4, 0.5, 0.3, 100),
            GiftKind::TallBox => s("Tall Box", 0.7, 1.5, 1.2, 0.5, 1.0, 150),
            GiftKind::Fruitcake => s("Fruitcake", 1.2, 0.6, 3.5, 0.7, 0.2, 120),
            GiftKind::Snowman => s("Snowman", 0.95, 1.35, 1.3, 0.3, 0.8, 180),
            GiftKind::IceBlock => s("Ice Block", 1.0, 0.8, 1.6, 0.16, 0.4, 200),
            GiftKind::Crate => s("Toy Crate", 1.6, 1.3, 2.6, 0.55, 0.7, 140),
            GiftKind::Sack => s("Santa's Sack", 1.3, 1.0, SACK_MASS, 0.9, 0.3, 0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Classic,
    Blizzard,
    HeavyHaul,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Classic, Mode::Blizzard, Mode::HeavyHaul];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Classic => "Classic",
            Mode::Blizzard => "Blizzard",
            Mode::HeavyHaul => "Heavy Haul",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Mode::Classic => "A calm night that turns gusty as the pile grows",
            Mode::Blizzard => "Howling gusts and slippery ice blocks from the first gift",
            Mode::HeavyHaul => "Fruitcakes and toy crates on a faster crane",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            Mode::Classic => "overloaded_sleigh_fable_best_classic",
            Mode::Blizzard => "overloaded_sleigh_fable_best_blizzard",
            Mode::HeavyHaul => "overloaded_sleigh_fable_best_heavy",
        }
    }

    pub fn next(self) -> Mode {
        match self {
            Mode::Classic => Mode::Blizzard,
            Mode::Blizzard => Mode::HeavyHaul,
            Mode::HeavyHaul => Mode::Classic,
        }
    }

    /// Selection weights in `GiftKind::ALL` order.
    fn weights(self, landed: u32) -> [f32; 8] {
        let late = if landed >= 6 { 1.0 } else { 0.0 };
        match self {
            Mode::Classic => [4.0, 2.5, 1.5, 1.0 * late, 1.2 * late, 0.8 * late, 1.5, 0.0],
            Mode::Blizzard => [3.0, 2.5, 1.5, 1.0, 1.2, 2.4, 1.2, 0.0],
            Mode::HeavyHaul => [1.5, 2.0, 1.0, 3.0, 0.6, 0.4 * late, 3.0, 0.0],
        }
    }
}

/// What the customer is paying for tonight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bounty {
    /// The original rates.
    Standard,
    /// Height pays triple.
    TallOrder,
    /// A flat bonus per gift aboard; height pays nothing.
    BulkOrder,
    /// Perfect-stack streaks pay double.
    Showpiece,
}

impl Bounty {
    pub const ALL: [Bounty; 4] = [
        Bounty::Standard,
        Bounty::TallOrder,
        Bounty::BulkOrder,
        Bounty::Showpiece,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Bounty::Standard => "Standard rates",
            Bounty::TallOrder => "Tall Order",
            Bounty::BulkOrder => "Bulk Order",
            Bounty::Showpiece => "Showpiece",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Bounty::Standard => "usual rates",
            Bounty::TallOrder => "height pays triple",
            Bounty::BulkOrder => "+80 per gift, height pays nothing",
            Bounty::Showpiece => "perfect streaks pay double",
        }
    }

    /// (flat bonus per gift, points per metre of perch height, points per combo step)
    fn rates(self) -> (u32, u32, u32) {
        match self {
            Bounty::Standard => (0, 20, 50),
            Bounty::TallOrder => (0, 60, 50),
            Bounty::BulkOrder => (80, 0, 50),
            Bounty::Showpiece => (0, 20, 100),
        }
    }
}

/// The night's orders: the yard's opening move. Everything here is fixed and announced before
/// the first gift leaves the hook, so the player can pick a loading plan to answer it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orders {
    /// Deck position of Santa's pre-loaded sack, if it is aboard.
    pub sack_x: Option<f32>,
    /// Gust direction: `0.0` alternates, `+1.0` always blows right, `-1.0` always left.
    pub prevailing: f32,
    pub bounty: Bounty,
}

impl Orders {
    /// An empty sleigh on an ordinary night.
    pub const PLAIN: Orders = Orders {
        sack_x: None,
        prevailing: 0.0,
        bounty: Bounty::Standard,
    };

    /// Draw a night's orders. Each part is independent, so the answers have to be combined:
    /// a sack and a wind that lean the same way call for a different pile than ones that cancel.
    pub fn roll(rng: &mut Rng) -> Orders {
        let sack_x = (rng.range_f32(0.0, 1.0) < 0.55).then(|| {
            let side = if rng.range_f32(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 };
            side * rng.range_f32(1.2, 1.75)
        });
        let w = rng.range_f32(0.0, 3.0);
        let prevailing = if w < 1.0 {
            0.0
        } else if w < 2.0 {
            1.0
        } else {
            -1.0
        };
        let bounty = Bounty::ALL[(rng.range_f32(0.0, 4.0) as usize).min(3)];
        Orders {
            sack_x,
            prevailing,
            bounty,
        }
    }

    pub fn sack_line(&self) -> &'static str {
        match self.sack_x {
            None => "The sleigh is empty",
            Some(x) if x < 0.0 => "Santa's sack is aboard on the left",
            Some(_) => "Santa's sack is aboard on the right",
        }
    }

    pub fn wind_line(&self) -> &'static str {
        if self.prevailing > 0.0 {
            "Every gust blows to the right →"
        } else if self.prevailing < 0.0 {
            "Every gust blows to the left ←"
        } else {
            "Gusts swap sides each time"
        }
    }

    /// One-line summary for the HUD.
    pub fn summary(&self) -> String {
        let sack = match self.sack_x {
            None => "Empty sleigh",
            Some(x) if x < 0.0 => "Sack ◀",
            Some(_) => "Sack ▶",
        };
        let wind = if self.prevailing > 0.0 {
            "Gusts →"
        } else if self.prevailing < 0.0 {
            "Gusts ←"
        } else {
            "Gusts ⇄"
        };
        format!("{sack} • {wind} • {}", self.bounty.name())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiftState {
    Falling,
    Resting,
    /// Face-down in the snow.
    Lost,
}

#[derive(Clone, Debug)]
pub struct Gift {
    pub id: u32,
    pub kind: GiftKind,
    pub state: GiftState,
    /// World-space centre.
    pub pos: Vec2,
    pub vel: Vec2,
    /// World rotation about +Z (for rendering).
    pub angle: f32,
    pub spin: f32,
    /// Sleigh-local centre x, base height and sliding speed (valid while resting).
    pub lx: f32,
    pub ly: f32,
    pub lvx: f32,
    /// Leftover tumble angle that eases out after landing (rendering only).
    pub settle: f32,
    /// Has not yet come to rest for the first time (first landing scores).
    pub fresh: bool,
    no_land: f32,
}

impl Gift {
    pub fn spec(&self) -> GiftSpec {
        self.kind.spec()
    }
    fn left(&self) -> f32 {
        self.lx - self.spec().w * 0.5
    }
    fn right(&self) -> f32 {
        self.lx + self.spec().w * 0.5
    }
    fn top(&self) -> f32 {
        self.ly + self.spec().h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Playing,
    /// Too many gifts lost: the crane stops while the avalanche plays out.
    Collapsing,
    Finished,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SleighEvent {
    Dropped,
    /// The hook's grip ran out and it let go by itself.
    Slipped,
    Landed {
        pos: Vec2,
        speed: f32,
        points: u32,
        perfect: bool,
        combo: u32,
        heavy: bool,
    },
    /// A loose gift thumped back down onto the pile (no score).
    Settled {
        pos: Vec2,
        speed: f32,
    },
    /// A falling gift clipped an edge and bounced away.
    Clipped {
        pos: Vec2,
    },
    /// A stacked gift lost its balance and toppled off its perch.
    Toppled {
        pos: Vec2,
    },
    Lost {
        pos: Vec2,
        lives_left: u32,
    },
    Finished {
        score: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewOutcome {
    /// Lands and stays; `true` when it would be a perfect centred stack.
    Rest(bool),
    Clip,
    Miss,
}

#[derive(Clone, Debug)]
pub struct DropPreview {
    pub points: Vec<Vec2>,
    pub outcome: PreviewOutcome,
    /// Sleigh-frame centre x and base height of the landing spot, when it would stay.
    pub landing: Option<(f32, f32)>,
}

enum Landing {
    None,
    Rest {
        lx: f32,
        ly: f32,
        perfect: bool,
        on_deck: bool,
    },
    Clip {
        dir: f32,
    },
}

#[derive(Clone, Debug)]
pub struct SleighSim {
    pub mode: Mode,
    pub orders: Orders,
    pub phase: Phase,
    pub elapsed: f32,
    /// Seconds before the hook lets go on its own (the first gift waits for the player).
    pub grip: f32,
    pub tilt: f32,
    pub tilt_vel: f32,
    pub gifts: Vec<Gift>,
    pub crane_phase: f32,
    pub hook_y: f32,
    pub held: Option<GiftKind>,
    pub next_kind: GiftKind,
    pub score: u32,
    pub combo: u32,
    pub best_combo: u32,
    pub landed: u32,
    pub lost: u32,
    pub lives: u32,
    pub best_height: f32,
    reload: f32,
    finish_timer: f32,
    next_id: u32,
    rng: Rng,
    events: Vec<SleighEvent>,
}

fn rot(tilt: f32, lx: f32, ly: f32) -> Vec2 {
    let (s, c) = tilt.sin_cos();
    Vec2::new(lx * c + ly * s, -lx * s + ly * c)
}

fn unrot(tilt: f32, d: Vec2) -> Vec2 {
    let (s, c) = tilt.sin_cos();
    Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c)
}

pub const PIVOT: Vec2 = Vec2::new(0.0, DECK_Y);

impl SleighSim {
    pub fn new(mode: Mode) -> Self {
        Self::with_seed(mode, 0x5EED_2026 + mode as u64 * 7919)
    }

    pub fn with_seed(mode: Mode, seed: u64) -> Self {
        Self::with_orders(mode, seed, Orders::PLAIN)
    }

    /// A fresh run whose orders are drawn from `seed`.
    pub fn with_rolled_orders(mode: Mode, seed: u64) -> Self {
        // Scramble first: xorshift's opening draws barely move for small or similar seeds.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let mut rng = Rng::new(z ^ (z >> 31));
        let orders = Orders::roll(&mut rng);
        Self::with_orders(mode, z, orders)
    }

    pub fn with_orders(mode: Mode, seed: u64, orders: Orders) -> Self {
        let mut sim = Self {
            mode,
            orders,
            phase: Phase::Playing,
            elapsed: 0.0,
            grip: f32::INFINITY,
            tilt: 0.0,
            tilt_vel: 0.0,
            gifts: Vec::new(),
            crane_phase: -std::f32::consts::FRAC_PI_2,
            hook_y: DECK_Y + 5.0,
            held: None,
            next_kind: GiftKind::Present,
            score: 0,
            combo: 0,
            best_combo: 0,
            landed: 0,
            lost: 0,
            lives: 3,
            best_height: 0.0,
            reload: 0.0,
            finish_timer: 0.0,
            next_id: 0,
            rng: Rng::new(seed),
            events: Vec::new(),
        };
        sim.held = Some(GiftKind::Present);
        sim.next_kind = sim.roll_kind();
        if let Some(x) = orders.sack_x {
            let spec = GiftKind::Sack.spec();
            sim.gifts.push(Gift {
                id: sim.next_id,
                kind: GiftKind::Sack,
                state: GiftState::Resting,
                pos: PIVOT + Vec2::new(x, spec.h * 0.5),
                vel: Vec2::ZERO,
                angle: 0.0,
                spin: 0.0,
                lx: x,
                ly: 0.0,
                lvx: 0.0,
                settle: 0.0,
                fresh: false,
                no_land: 0.0,
            });
            sim.next_id += 1;
            // Start with the suspension already settled under the sack.
            sim.tilt = SACK_MASS * G * x / (SPRING_K - SACK_MASS * G * spec.h * 0.5);
        }
        sim
    }

    /// How long the hook holds a fresh gift before it slips: a sweep and a quarter, so every
    /// spot comes round at least twice, and it shrinks as the crane speeds up.
    pub fn grip_time(&self) -> f32 {
        1.25 * std::f32::consts::TAU / self.crane_omega()
    }

    /// Remaining grip as a fraction (1 = fresh), or `None` when nothing is on a timer.
    pub fn grip_fraction(&self) -> Option<f32> {
        (self.held.is_some() && self.grip.is_finite()).then(|| (self.grip / self.grip_time()).clamp(0.0, 1.0))
    }

    pub fn drain_events(&mut self) -> Vec<SleighEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn lives_left(&self) -> u32 {
        self.lives.saturating_sub(self.lost)
    }

    fn roll_kind(&mut self) -> GiftKind {
        let weights = self.mode.weights(self.landed);
        let total: f32 = weights.iter().sum();
        let mut pick = self.rng.range_f32(0.0, total);
        for (kind, w) in GiftKind::ALL.iter().zip(weights) {
            if pick < w {
                return *kind;
            }
            pick -= w;
        }
        GiftKind::Present
    }

    // ----- Crane ---------------------------------------------------------------------------

    pub fn crane_amplitude(&self) -> f32 {
        DECK_HALF + 0.4
    }

    pub fn crane_omega(&self) -> f32 {
        let base = match self.mode {
            Mode::Classic => 1.05,
            Mode::Blizzard => 1.15,
            Mode::HeavyHaul => 1.45,
        };
        (base + 0.025 * self.landed as f32).min(base + 0.9)
    }

    pub fn crane_x(&self) -> f32 {
        self.crane_amplitude() * self.crane_phase.sin()
    }

    pub fn crane_vx(&self) -> f32 {
        self.crane_amplitude() * self.crane_omega() * self.crane_phase.cos()
    }

    fn held_spawn(&self, kind: GiftKind) -> (Vec2, Vec2) {
        let spec = kind.spec();
        (
            Vec2::new(self.crane_x(), self.hook_y - spec.h * 0.5 - 0.25),
            Vec2::new(self.crane_vx() * 0.5, 0.0),
        )
    }

    /// World-space centre of the gift dangling from the hook, if any.
    pub fn held_pos(&self) -> Option<(GiftKind, Vec2)> {
        self.held.map(|k| (k, self.held_spawn(k).0))
    }

    pub fn drop_gift(&mut self) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        let Some(kind) = self.held.take() else {
            return false;
        };
        let (pos, vel) = self.held_spawn(kind);
        self.gifts.push(Gift {
            id: self.next_id,
            kind,
            state: GiftState::Falling,
            pos,
            vel,
            angle: 0.0,
            spin: 0.0,
            lx: 0.0,
            ly: 0.0,
            lvx: 0.0,
            settle: 0.0,
            fresh: true,
            no_land: 0.0,
        });
        self.next_id += 1;
        self.reload = 0.65;
        self.events.push(SleighEvent::Dropped);
        true
    }

    // ----- Wind ----------------------------------------------------------------------------

    fn gust_strength(&self) -> f32 {
        let n = self.landed as f32;
        match self.mode {
            Mode::Classic if self.landed < 5 => 0.0,
            Mode::Classic => (0.8 + 0.12 * n).min(3.2),
            Mode::Blizzard => (2.0 + 0.12 * n).min(4.6),
            Mode::HeavyHaul if self.landed < 4 => 0.0,
            Mode::HeavyHaul => (1.4 + 0.1 * n).min(3.0),
        }
    }

    fn gust_cycle(&self) -> (f32, f32) {
        const PERIOD: f32 = 10.0;
        let cycle = (self.elapsed / PERIOD).floor();
        let dir = if self.orders.prevailing != 0.0 {
            self.orders.prevailing.signum()
        } else if (cycle as i64).rem_euclid(2) == 0 {
            1.0
        } else {
            -1.0
        };
        (self.elapsed - cycle * PERIOD, dir)
    }

    /// Horizontal wind acceleration (+x blows right). Gusts arrive on a steady 10 s rhythm,
    /// alternating direction.
    pub fn wind(&self) -> f32 {
        let strength = self.gust_strength();
        if strength <= 0.0 {
            return 0.0;
        }
        let (s, dir) = self.gust_cycle();
        let env = if (6.0..9.5).contains(&s) {
            ((s - 6.0) / 3.5 * std::f32::consts::PI).sin()
        } else {
            0.0
        };
        let breeze = if self.mode == Mode::Blizzard {
            0.5 * (self.elapsed * 0.7).sin()
        } else {
            0.0
        };
        dir * strength * env + breeze
    }

    /// Direction of a gust that is about to hit (telegraph window), if any.
    pub fn gust_warning(&self) -> Option<f32> {
        if self.gust_strength() <= 0.0 {
            return None;
        }
        let (s, dir) = self.gust_cycle();
        (4.2..6.0).contains(&s).then_some(dir)
    }

    // ----- Stack queries -------------------------------------------------------------------

    /// Height of the pile above the deck (in the sleigh's frame).
    pub fn stack_height(&self) -> f32 {
        self.gifts
            .iter()
            .filter(|g| g.state == GiftState::Resting)
            .map(Gift::top)
            .fold(0.0, f32::max)
    }

    pub fn stacked_count(&self) -> usize {
        self.gifts.iter().filter(|g| g.state == GiftState::Resting).count()
    }

    fn landing_test(&self, g: &Gift) -> Landing {
        let spec = g.spec();
        let local = unrot(self.tilt, g.pos - PIVOT);
        let local_vy = unrot(self.tilt, g.vel).y;
        if local_vy > 0.0 {
            return Landing::None;
        }
        let bottom = local.y - spec.h * 0.5;
        let (left, right) = (local.x - spec.w * 0.5, local.x + spec.w * 0.5);

        // (top, overlap-left, overlap-right, is_deck)
        let mut cands: Vec<(f32, f32, f32, bool)> = Vec::new();
        let mut consider = |top: f32, l: f32, r: f32, deck: bool| {
            let (lo, hi) = (left.max(l), right.min(r));
            if hi - lo > MIN_OVERLAP && top <= bottom + LAND_WINDOW {
                cands.push((top, lo, hi, deck));
            }
        };
        consider(0.0, -DECK_HALF, DECK_HALF, true);
        for o in &self.gifts {
            if o.state == GiftState::Resting && o.id != g.id {
                consider(o.top(), o.left(), o.right(), false);
            }
        }
        let surface = cands.iter().map(|c| c.0).fold(f32::NEG_INFINITY, f32::max);
        if cands.is_empty() || bottom > surface {
            return Landing::None;
        }
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let mut on_deck = false;
        let mut supports = 0;
        let mut centre = 0.0;
        for c in cands.iter().filter(|c| c.0 >= surface - SUPPORT_TOL) {
            lo = lo.min(c.1);
            hi = hi.max(c.2);
            on_deck |= c.3;
            supports += 1;
            centre = (c.1 + c.2) * 0.5;
        }
        if local.x >= lo - 0.02 && local.x <= hi + 0.02 {
            // "Perfect": squarely centred on a single gift below, with nearly full contact.
            let perfect = !on_deck && supports == 1 && (local.x - centre).abs() < 0.1 && (hi - lo) > spec.w * 0.55;
            Landing::Rest {
                lx: local.x,
                ly: surface,
                perfect,
                on_deck,
            }
        } else {
            Landing::Clip {
                dir: if local.x > (lo + hi) * 0.5 { 1.0 } else { -1.0 },
            }
        }
    }

    /// Simulate where the dangling gift would end up if released right now.
    pub fn predict_drop(&self) -> Option<DropPreview> {
        let kind = self.held?;
        if self.phase != Phase::Playing {
            return None;
        }
        let (pos, vel) = self.held_spawn(kind);
        let mut g = Gift {
            id: u32::MAX,
            kind,
            state: GiftState::Falling,
            pos,
            vel,
            angle: 0.0,
            spin: 0.0,
            lx: 0.0,
            ly: 0.0,
            lvx: 0.0,
            settle: 0.0,
            fresh: true,
            no_land: 0.0,
        };
        let wind = self.wind();
        let dt = 1.0 / 120.0;
        let mut points = vec![g.pos];
        for i in 0..900 {
            Self::integrate_fall(&mut g, wind, dt);
            if i % 4 == 3 {
                points.push(g.pos);
            }
            if g.pos.y - g.spec().w.min(g.spec().h) * 0.5 <= SNOW_Y {
                points.push(g.pos);
                return Some(DropPreview {
                    points,
                    outcome: PreviewOutcome::Miss,
                    landing: None,
                });
            }
            match self.landing_test(&g) {
                Landing::None => {}
                Landing::Rest { lx, ly, perfect, .. } => {
                    points.push(g.pos);
                    return Some(DropPreview {
                        points,
                        outcome: PreviewOutcome::Rest(perfect),
                        landing: Some((lx, ly)),
                    });
                }
                Landing::Clip { .. } => {
                    points.push(g.pos);
                    return Some(DropPreview {
                        points,
                        outcome: PreviewOutcome::Clip,
                        landing: None,
                    });
                }
            }
        }
        Some(DropPreview {
            points,
            outcome: PreviewOutcome::Miss,
            landing: None,
        })
    }

    fn integrate_fall(g: &mut Gift, wind: f32, dt: f32) {
        g.vel.y -= G * dt;
        g.vel.x += wind * g.spec().wind_exposure * 0.8 * dt;
        g.pos += g.vel * dt;
        g.angle += g.spin * dt;
    }

    /// Would a cautious player let go right now? True when the sleigh has stopped rocking,
    /// nothing is mid-air, and the drop line promises a safe landing near the middle.
    /// Drives the demo autopilot.
    pub fn safe_to_drop(&self) -> bool {
        if self.tilt_vel.abs() >= 0.03 || self.gifts.iter().any(|g| g.state == GiftState::Falling) {
            return false;
        }
        // With the grip nearly gone, anywhere that holds will do.
        let hurried = self.grip < 1.0;
        self.predict_drop().is_some_and(|p| {
            matches!(p.outcome, PreviewOutcome::Rest(_))
                && (hurried || p.points.last().is_some_and(|end| end.x.abs() < 1.5))
        })
    }

    // ----- Stepping ------------------------------------------------------------------------

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        if self.phase == Phase::Finished {
            return;
        }
        let wind = self.wind();

        if self.phase == Phase::Playing {
            self.crane_phase += self.crane_omega() * dt;
            if self.held.is_none() {
                self.reload -= dt;
                if self.reload <= 0.0 {
                    self.held = Some(self.next_kind);
                    self.next_kind = self.roll_kind();
                    self.grip = self.grip_time();
                }
            } else {
                self.grip -= dt;
                if self.grip <= 0.0 {
                    self.drop_gift();
                    self.events.push(SleighEvent::Slipped);
                }
            }
        }
        // The hook climbs quickly to stay clear of the pile and sinks back slowly.
        let target = DECK_Y + self.stack_height() + 4.2;
        let rate = if target > self.hook_y { 5.0 } else { 0.8 };
        self.hook_y += (target - self.hook_y) * (1.0 - (-rate * dt).exp());

        self.step_resting(wind, dt);
        self.step_sleigh(wind, dt);
        self.step_falling(wind, dt);

        let h = self.stack_height();
        if self.phase == Phase::Playing && h > self.best_height {
            self.best_height = h;
        }

        if self.phase == Phase::Playing && self.lost >= self.lives {
            self.phase = Phase::Collapsing;
            self.held = None;
            self.finish_timer = 1.2;
        }
        if self.phase == Phase::Collapsing {
            let busy = self.gifts.iter().any(|g| g.state == GiftState::Falling);
            if !busy {
                self.finish_timer -= dt;
                if self.finish_timer <= 0.0 {
                    self.phase = Phase::Finished;
                    self.events.push(SleighEvent::Finished { score: self.score });
                }
            }
        }
    }

    fn step_resting(&mut self, wind: f32, dt: f32) {
        let tilt = self.tilt;
        let (sin_t, cos_t) = tilt.sin_cos();
        let mut order: Vec<usize> = (0..self.gifts.len())
            .filter(|&i| self.gifts[i].state == GiftState::Resting)
            .collect();
        order.sort_by(|&a, &b| self.gifts[a].ly.total_cmp(&self.gifts[b].ly));

        for &i in &order {
            let (spec, lx, ly, lvx) = {
                let g = &self.gifts[i];
                (g.spec(), g.lx, g.ly, g.lvx)
            };
            let (left, right) = (lx - spec.w * 0.5, lx + spec.w * 0.5);

            // Find whatever is holding this gift up.
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            let mut support_v = 0.0;
            let mut supports = 0;
            if ly < SUPPORT_TOL {
                let (l, h) = (left.max(-DECK_HALF), right.min(DECK_HALF));
                if h - l > MIN_OVERLAP {
                    lo = l;
                    hi = h;
                    supports += 1;
                }
            }
            for &j in &order {
                let o = &self.gifts[j];
                if j == i || o.state != GiftState::Resting || (o.top() - ly).abs() > SUPPORT_TOL {
                    continue;
                }
                let (l, h) = (left.max(o.left()), right.min(o.right()));
                if h - l > MIN_OVERLAP {
                    lo = lo.min(l);
                    hi = hi.max(h);
                    support_v += o.lvx;
                    supports += 1;
                }
            }

            let frame_vel = |lvx: f32| rot(tilt, lvx, 0.0);
            if supports == 0 {
                let g = &mut self.gifts[i];
                g.state = GiftState::Falling;
                g.vel = frame_vel(lvx);
                g.spin = 0.0;
                g.no_land = 0.0;
                continue;
            }
            let support_v = support_v / supports as f32;

            // Coulomb friction against the supporting surface.
            let drive = G * sin_t + wind * spec.wind_exposure * cos_t;
            let grip = spec.friction * G * cos_t.max(0.0);
            let rel = lvx - support_v;
            let new_rel = if rel.abs() < 0.02 {
                if drive.abs() <= grip {
                    0.0
                } else {
                    rel + (drive - drive.signum() * grip) * dt
                }
            } else {
                let r = rel + (drive - rel.signum() * grip) * dt;
                if r * rel < 0.0 && drive.abs() <= grip { 0.0 } else { r }
            };
            let lvx = support_v + new_rel;
            let lx = lx + lvx * dt;

            // Gravity line through the centre of mass must stay over the support.
            let lean = lx + spec.h * 0.5 * (sin_t / cos_t.max(0.2));
            let g = &mut self.gifts[i];
            g.lx = lx;
            g.lvx = lvx;
            g.settle *= (-14.0 * dt).exp();
            if lean < lo - 0.03 || lean > hi + 0.03 {
                let dir = if lean > hi { 1.0 } else { -1.0 };
                g.state = GiftState::Falling;
                g.pos = PIVOT + rot(tilt, lx, ly + spec.h * 0.5);
                g.vel = frame_vel(lvx) + Vec2::new(dir * 1.8, 0.5);
                g.spin = -dir * 4.5;
                g.angle = -tilt;
                g.no_land = 0.25;
                self.events.push(SleighEvent::Toppled { pos: g.pos });
            } else {
                g.pos = PIVOT + rot(tilt, lx, ly + spec.h * 0.5);
                g.angle = -tilt + g.settle;
                g.vel = Vec2::ZERO;
            }
        }
    }

    fn step_sleigh(&mut self, wind: f32, dt: f32) {
        let (sin_t, cos_t) = self.tilt.sin_cos();
        let mut torque = 0.0;
        let mut inertia = SLEIGH_INERTIA;
        for g in self.gifts.iter().filter(|g| g.state == GiftState::Resting) {
            let spec = g.spec();
            let cy = g.ly + spec.h * 0.5;
            torque += spec.mass * G * (g.lx * cos_t + cy * sin_t);
            torque += spec.mass * wind * spec.wind_exposure * cy * cos_t;
            inertia += spec.mass * (g.lx * g.lx + cy * cy);
        }
        let damping = 0.5 * (SPRING_K * inertia).sqrt();
        let acc = (torque - SPRING_K * self.tilt - damping * self.tilt_vel) / inertia;
        self.tilt_vel += acc * dt;
        self.tilt += self.tilt_vel * dt;
        if self.tilt.abs() > MAX_TILT {
            // Runner digs into the snow.
            self.tilt = self.tilt.clamp(-MAX_TILT, MAX_TILT);
            self.tilt_vel = 0.0;
        }
    }

    fn sleigh_inertia(&self) -> f32 {
        let mut inertia = SLEIGH_INERTIA;
        for g in self.gifts.iter().filter(|g| g.state == GiftState::Resting) {
            let cy = g.ly + g.spec().h * 0.5;
            inertia += g.spec().mass * (g.lx * g.lx + cy * cy);
        }
        inertia
    }

    fn step_falling(&mut self, wind: f32, dt: f32) {
        for i in 0..self.gifts.len() {
            if self.gifts[i].state != GiftState::Falling {
                continue;
            }
            {
                let g = &mut self.gifts[i];
                Self::integrate_fall(g, wind, dt);
                g.no_land -= dt;
            }
            let g = &self.gifts[i];
            let spec = g.spec();

            if g.pos.y - spec.w.min(spec.h) * 0.5 <= SNOW_Y {
                let pos = g.pos;
                let g = &mut self.gifts[i];
                g.state = GiftState::Lost;
                g.vel = Vec2::ZERO;
                g.spin = 0.0;
                g.fresh = false;
                self.lost += 1;
                self.combo = 0;
                self.events.push(SleighEvent::Lost {
                    pos,
                    lives_left: self.lives.saturating_sub(self.lost),
                });
                continue;
            }
            if g.no_land > 0.0 {
                continue;
            }
            match self.landing_test(g) {
                Landing::None => {}
                Landing::Clip { dir } => {
                    let g = &mut self.gifts[i];
                    g.vel.x = dir * g.vel.x.abs().max(2.4);
                    g.vel.y = 0.8;
                    g.spin = -dir * 5.0;
                    g.no_land = 0.22;
                    let pos = g.pos;
                    self.events.push(SleighEvent::Clipped { pos });
                }
                Landing::Rest {
                    lx,
                    ly,
                    perfect,
                    on_deck,
                } => {
                    let tilt = self.tilt;
                    let local_vel = unrot(tilt, self.gifts[i].vel);
                    let impact = (-local_vel.y).max(0.0);
                    // The thump rocks the whole sleigh.
                    self.tilt_vel += 0.6 * spec.mass * impact * lx / self.sleigh_inertia();

                    let was_fresh = self.gifts[i].fresh;
                    let g = &mut self.gifts[i];
                    g.state = GiftState::Resting;
                    g.lx = lx;
                    g.ly = ly;
                    g.lvx = local_vel.x * 0.5;
                    g.pos = PIVOT + rot(tilt, lx, ly + spec.h * 0.5);
                    // Ease the leftover tumble out to the nearest half-turn.
                    let rel = g.angle + tilt;
                    let half = std::f32::consts::PI;
                    g.settle = rel - (rel / half).round() * half;
                    g.spin = 0.0;
                    g.vel = Vec2::ZERO;
                    g.fresh = false;
                    let pos = g.pos;

                    if was_fresh {
                        self.landed += 1;
                        self.combo = if perfect { self.combo + 1 } else { 0 };
                        self.best_combo = self.best_combo.max(self.combo);
                        let (flat, per_m, per_combo) = self.orders.bounty.rates();
                        let points = spec.value + flat + per_m * ly.floor() as u32 + per_combo * self.combo;
                        self.score += points;
                        self.events.push(SleighEvent::Landed {
                            pos,
                            speed: impact,
                            points,
                            perfect,
                            combo: self.combo,
                            heavy: spec.mass >= 2.5,
                        });
                    } else {
                        let _ = on_deck;
                        self.events.push(SleighEvent::Settled { pos, speed: impact });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn run(sim: &mut SleighSim, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            sim.step(DT);
        }
    }

    /// Place a gift from the crane at an exact x with no sideways momentum.
    fn drop_at(sim: &mut SleighSim, kind: GiftKind, x: f32) {
        let spec = kind.spec();
        sim.gifts.push(Gift {
            id: sim.next_id,
            kind,
            state: GiftState::Falling,
            pos: Vec2::new(x, DECK_Y + sim.stack_height() + 3.0 + spec.h * 0.5),
            vel: Vec2::ZERO,
            angle: 0.0,
            spin: 0.0,
            lx: 0.0,
            ly: 0.0,
            lvx: 0.0,
            settle: 0.0,
            fresh: true,
            no_land: 0.0,
        });
        sim.next_id += 1;
        run(sim, 2.5);
    }

    #[test]
    fn gift_lands_on_deck_and_scores() {
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::Present, 0.0);
        assert_eq!(sim.stacked_count(), 1);
        assert_eq!(sim.landed, 1);
        assert_eq!(sim.score, 100);
        let g = &sim.gifts[0];
        assert!(g.ly.abs() < 1e-4 && g.lx.abs() < 0.05);
        assert!((sim.stack_height() - 0.9).abs() < 1e-4);
    }

    #[test]
    fn centred_column_stacks_perfectly_and_builds_combo() {
        let mut sim = SleighSim::new(Mode::Classic);
        for _ in 0..5 {
            drop_at(&mut sim, GiftKind::Present, 0.0);
        }
        assert_eq!(sim.stacked_count(), 5);
        assert!((sim.stack_height() - 4.5).abs() < 0.01);
        assert_eq!(sim.combo, 4, "four gifts landed squarely on another gift");
        assert!(sim.tilt.abs() < 0.02);
    }

    #[test]
    fn off_centre_load_tilts_the_sleigh_that_way() {
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::Fruitcake, 1.8);
        run(&mut sim, 4.0);
        assert!(sim.tilt > 0.02, "tilt {}", sim.tilt);
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::Fruitcake, -1.8);
        run(&mut sim, 4.0);
        assert!(sim.tilt < -0.02, "tilt {}", sim.tilt);
    }

    #[test]
    fn landing_thump_rocks_the_sleigh() {
        let mut sim = SleighSim::new(Mode::Classic);
        let mut peak: f32 = 0.0;
        sim.gifts.clear();
        drop_at(&mut sim, GiftKind::Present, 0.0);
        let spec = GiftKind::Crate.spec();
        sim.gifts.push(Gift {
            id: 99,
            kind: GiftKind::Crate,
            state: GiftState::Falling,
            pos: Vec2::new(1.6, DECK_Y + 4.0 + spec.h * 0.5),
            vel: Vec2::ZERO,
            angle: 0.0,
            spin: 0.0,
            lx: 0.0,
            ly: 0.0,
            lvx: 0.0,
            settle: 0.0,
            fresh: true,
            no_land: 0.0,
        });
        for _ in 0..360 {
            sim.step(DT);
            peak = peak.max(sim.tilt);
        }
        run(&mut sim, 6.0);
        assert!(peak > sim.tilt * 1.3, "peak {peak} vs settled {}", sim.tilt);
        assert_eq!(sim.stacked_count(), 2);
    }

    #[test]
    fn gift_past_the_edge_is_lost_in_the_snow() {
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::Present, DECK_HALF + 0.7);
        assert_eq!(sim.stacked_count(), 0);
        assert_eq!(sim.lost, 1);
        assert_eq!(sim.lives_left(), 2);
        assert!(sim.drain_events().iter().any(|e| matches!(e, SleighEvent::Lost { .. })));
    }

    #[test]
    fn overhanging_gift_clips_the_edge_and_tumbles_off() {
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::Present, 0.0);
        sim.drain_events();
        // Centre of mass hangs past the lower gift's edge (half-width 0.45) and well
        // clear of the deck edge, so it clips and drops onto the deck beside it.
        drop_at(&mut sim, GiftKind::Present, 0.6);
        let events = sim.drain_events();
        assert!(events.iter().any(|e| matches!(e, SleighEvent::Clipped { .. })));
        assert_eq!(sim.stacked_count(), 2);
        let second = &sim.gifts[1];
        assert!(second.ly.abs() < 1e-4, "ended up on the deck, ly {}", second.ly);
        assert!(second.lx > 0.9);
    }

    #[test]
    fn long_box_bridges_two_columns() {
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::Present, -0.7);
        drop_at(&mut sim, GiftKind::Present, 0.7);
        drop_at(&mut sim, GiftKind::LongBox, 0.0);
        assert_eq!(sim.stacked_count(), 3);
        let bridge = &sim.gifts[2];
        assert!((bridge.ly - 0.9).abs() < 1e-4);
        run(&mut sim, 5.0);
        assert_eq!(sim.stacked_count(), 3);
    }

    #[test]
    fn removing_a_support_makes_the_gifts_above_fall() {
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::Crate, 0.0);
        drop_at(&mut sim, GiftKind::Present, 0.0);
        assert!((sim.gifts[1].ly - 1.3).abs() < 1e-4);
        sim.gifts[0].state = GiftState::Lost;
        run(&mut sim, 2.0);
        assert_eq!(sim.gifts[1].state, GiftState::Resting);
        assert!(sim.gifts[1].ly.abs() < 1e-4, "dropped onto the deck");
        assert_eq!(sim.landed, 2, "re-landing does not score again");
    }

    #[test]
    fn steep_tilt_slides_ice_before_presents() {
        let mut sim = SleighSim::new(Mode::Classic);
        drop_at(&mut sim, GiftKind::IceBlock, -1.0);
        drop_at(&mut sim, GiftKind::Present, 1.0);
        let (ice0, box0) = (sim.gifts[0].lx, sim.gifts[1].lx);
        // Hold the deck at ~11 degrees: enough to beat ice friction, not wrapping paper.
        for _ in 0..120 {
            sim.tilt = 0.2;
            sim.tilt_vel = 0.0;
            sim.step_resting(0.0, DT);
        }
        assert!(sim.gifts[0].lx > ice0 + 0.1, "ice slid downhill");
        assert!((sim.gifts[1].lx - box0).abs() < 1e-3, "present held firm");
    }

    #[test]
    fn three_lost_gifts_end_the_run() {
        let mut sim = SleighSim::new(Mode::Classic);
        for _ in 0..3 {
            drop_at(&mut sim, GiftKind::Present, -DECK_HALF - 0.8);
        }
        run(&mut sim, 3.0);
        assert_eq!(sim.phase, Phase::Finished);
        assert!(!sim.drop_gift());
        assert!(
            sim.drain_events()
                .iter()
                .any(|e| matches!(e, SleighEvent::Finished { .. }))
        );
    }

    #[test]
    fn a_greedy_single_tower_eventually_avalanches() {
        let mut sim = SleighSim::new(Mode::Classic);
        let mut count = 0;
        while sim.phase == Phase::Playing && count < 60 {
            // A hair off-centre, like any real player.
            sim.gifts.push(Gift {
                id: sim.next_id,
                kind: GiftKind::Crate,
                state: GiftState::Falling,
                pos: Vec2::new(0.05, DECK_Y + sim.stack_height() + 3.0),
                vel: Vec2::ZERO,
                angle: 0.0,
                spin: 0.0,
                lx: 0.0,
                ly: 0.0,
                lvx: 0.0,
                settle: 0.0,
                fresh: true,
                no_land: 0.0,
            });
            sim.next_id += 1;
            run(&mut sim, 2.5);
            count += 1;
        }
        assert!(count > 6, "tower fell far too early ({count})");
        assert!(count < 60, "an endless tower should not be stable");
        run(&mut sim, 8.0);
        assert_eq!(sim.phase, Phase::Finished);
    }

    #[test]
    fn preview_matches_a_real_drop() {
        let mut sim = SleighSim::new(Mode::Classic);
        run(&mut sim, 0.9);
        let preview = sim.predict_drop().expect("gift on the hook");
        let end = *preview.points.last().unwrap();
        assert!(sim.drop_gift());
        run(&mut sim, 3.0);
        match preview.outcome {
            PreviewOutcome::Rest(_) => {
                assert_eq!(sim.stacked_count(), 1);
                assert!((sim.gifts[0].pos.x - end.x).abs() < 0.6);
            }
            PreviewOutcome::Miss => assert_eq!(sim.lost, 1),
            PreviewOutcome::Clip => {}
        }
    }

    #[test]
    fn crane_reloads_and_wind_only_arrives_later_in_classic() {
        let mut sim = SleighSim::new(Mode::Classic);
        assert!(sim.held.is_some());
        for t in 0..400 {
            sim.elapsed = t as f32 * 0.1;
            assert_eq!(sim.wind(), 0.0);
        }
        sim.elapsed = 0.0;
        assert!(sim.drop_gift());
        assert!(sim.held.is_none());
        assert!(!sim.drop_gift());
        run(&mut sim, 1.0);
        assert!(sim.held.is_some());

        let mut blizzard = SleighSim::new(Mode::Blizzard);
        let mut peak: f32 = 0.0;
        for _ in 0..(12.0 / DT) as usize {
            blizzard.step(DT);
            peak = peak.max(blizzard.wind().abs());
        }
        assert!(peak > 1.5);
    }

    /// A patient player who waits for the sleigh to stop rocking and only lets go when the
    /// drop line promises a safe landing near the middle
    /// should be able to build a decent pile in every mode before greed wins.
    #[test]
    fn a_careful_player_builds_a_real_pile_in_every_mode() {
        for mode in Mode::ALL {
            let mut sim = SleighSim::new(mode);
            let mut steps = 0;
            while sim.phase != Phase::Finished && steps < 120 * 600 {
                if steps % 6 == 0 && sim.safe_to_drop() {
                    sim.drop_gift();
                }
                sim.step(DT);
                steps += 1;
            }
            assert!(sim.landed >= 10, "{mode:?} only landed {}", sim.landed);
            assert!(sim.best_height > 5.0, "{mode:?} only reached {}", sim.best_height);
            assert_eq!(sim.phase, Phase::Finished, "{mode:?} never collapsed");
        }
    }

    #[test]
    fn the_hook_lets_go_by_itself_so_waiting_is_not_free() {
        let mut sim = SleighSim::new(Mode::Classic);
        // The first gift waits for the player to read the orders.
        run(&mut sim, 30.0);
        assert!(sim.held.is_some() && sim.grip_fraction().is_none());
        assert!(sim.drop_gift());
        sim.drain_events();
        // After that an idle player is dragged along until the run ends.
        run(&mut sim, 1.0);
        assert!(sim.grip_fraction().is_some());
        let limit = sim.grip_time();
        run(&mut sim, limit + 0.1);
        assert!(sim.drain_events().contains(&SleighEvent::Slipped));
        run(&mut sim, 400.0);
        assert_eq!(sim.phase, Phase::Finished, "an idle run must end");
    }

    #[test]
    fn a_preloaded_sack_leans_the_sleigh_and_is_part_of_the_pile() {
        let orders = Orders {
            sack_x: Some(-1.6),
            ..Orders::PLAIN
        };
        let mut sim = SleighSim::with_orders(Mode::Classic, 7, orders);
        assert_eq!(sim.stacked_count(), 1);
        let start = sim.tilt;
        assert!(start < -0.05, "tilt {start}");
        run(&mut sim, 3.0);
        assert!((sim.tilt - start).abs() < 0.01, "starts already settled");
        assert_eq!((sim.landed, sim.score), (0, 0), "the sack scores nothing");
        // Gifts can be stacked on it like on anything else.
        drop_at(&mut sim, GiftKind::Present, -1.6);
        assert!((sim.gifts[1].ly - 1.0).abs() < 1e-3);
    }

    #[test]
    fn prevailing_orders_fix_the_gust_direction() {
        for dir in [-1.0_f32, 1.0] {
            let orders = Orders {
                prevailing: dir,
                ..Orders::PLAIN
            };
            let mut sim = SleighSim::with_orders(Mode::Blizzard, 7, orders);
            let mut warned = 0;
            for _ in 0..(45.0 / DT) as usize {
                sim.step(DT);
                if let Some(w) = sim.gust_warning() {
                    assert_eq!(w, dir);
                    warned += 1;
                }
                if sim.wind().abs() > 1.0 {
                    assert_eq!(sim.wind().signum(), dir);
                }
            }
            assert!(warned > 0);
        }
    }

    #[test]
    fn bounties_change_what_a_landing_pays() {
        let pay = |bounty: Bounty| {
            let mut sim = SleighSim::with_orders(
                Mode::Classic,
                7,
                Orders {
                    bounty,
                    ..Orders::PLAIN
                },
            );
            drop_at(&mut sim, GiftKind::Crate, 0.0);
            drop_at(&mut sim, GiftKind::Present, 0.0);
            sim.score
        };
        // Crate on deck (140) + present perched 1.3 m up, perfectly (100 + height + combo).
        assert_eq!(pay(Bounty::Standard), 140 + 100 + 20 + 50);
        assert_eq!(pay(Bounty::TallOrder), 140 + 100 + 60 + 50);
        assert_eq!(pay(Bounty::BulkOrder), 140 + 80 + 100 + 80 + 50);
        assert_eq!(pay(Bounty::Showpiece), 140 + 100 + 20 + 100);
    }

    #[test]
    fn rolled_orders_vary_but_repeat_for_a_seed() {
        let a = SleighSim::with_rolled_orders(Mode::Classic, 42).orders;
        assert_eq!(a, SleighSim::with_rolled_orders(Mode::Classic, 42).orders);
        let mut sacks = 0;
        let mut winds = [0; 3];
        let mut bounties = [0; 4];
        for seed in 1..=200u64 {
            let o = SleighSim::with_rolled_orders(Mode::Classic, seed * 7717).orders;
            if let Some(x) = o.sack_x {
                sacks += 1;
                assert!((1.2..=1.75).contains(&x.abs()));
            }
            winds[(o.prevailing + 1.0) as usize] += 1;
            bounties[Bounty::ALL.iter().position(|b| *b == o.bounty).unwrap()] += 1;
        }
        assert!((60..=160).contains(&sacks), "sacks {sacks}");
        assert!(winds.iter().all(|&n| n > 30), "{winds:?}");
        assert!(bounties.iter().all(|&n| n > 20), "{bounties:?}");
    }

    #[test]
    fn simulation_is_deterministic() {
        let play = || {
            let mut sim = SleighSim::new(Mode::Blizzard);
            for i in 0..4000 {
                if i % 170 == 60 {
                    sim.drop_gift();
                }
                sim.step(DT);
            }
            (sim.score, sim.landed, sim.lost, sim.tilt.to_bits())
        };
        assert_eq!(play(), play());
    }
}
