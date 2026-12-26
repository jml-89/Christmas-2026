//! Yeti Surflympics V2: a two-minute freestyle heat on a polar sea with automatic
//! underwater hydrofoil carving, quantized split-screen Trick / Affix inputs,
//! procedural Star Rails, Water Skimming, and push-your-luck combo banking.
//!
//! Left input (`Action::Trick`): quantized 360° flips, Rail Pop Flips, Wave Pop Flips,
//! and Breach Flips.
//! Right input (`Action::Affix`): timed Star Rail snaps, Super Lip Launches, Water Skim
//! snaps, and Crest Launches (with anti-spam lockout).

use std::f32::consts::{PI, TAU};

use engine::sim::Rng;
use glam::Vec2;

pub const GRAVITY: f32 = 14.0;
/// Base paddling/hydrofoil cruise speed under water, m/s.
pub const CRUISE: f32 = 15.0;
/// Maximum attainable speed, m/s.
pub const MAX_SPEED: f32 = 84.0;
/// Soft aerodynamic drag kicks in above this speed, m/s.
pub const SOFT_DRAG_SPEED: f32 = 62.0;

const WATER_THRUST: f32 = 22.0;
const WATER_DRAG_BASE: f32 = 0.14;
const WATER_DRAG_PER_SPEED: f32 = 0.36;

/// Automatic breach angle after a clean dive (~60°).
pub const EXIT_ANGLE_CLEAN: f32 = 1.04;
/// Automatic breach angle after a sloppy/flop dive (~53°).
pub const EXIT_ANGLE_SLOPPY: f32 = 0.92;

/// Seconds one quantized 360° flip takes.
pub const FLIP_TIME: f32 = 0.50;
pub const AIR_SPIN: f32 = TAU / FLIP_TIME;
/// How fast the board settles its nose onto the flight path when not flipping.
pub const SETTLE: f32 = 7.5;
pub const HEAT_SECONDS: f32 = 120.0;

/// Nose within this of the flight path at splashdown: clean entry.
pub const CLEAN_ERR: f32 = 0.38;
/// Beyond this: belly flop.
pub const FLOP_ERR: f32 = 0.95;
/// Fair landing forgiveness when a flip is practically done at water contact.
pub const FLIP_FINISH_FORGIVE: f32 = 0.16;
/// Hops shorter than this are not judged.
pub const MIN_JUDGED_AIR: f32 = 0.35;

/// Duration of the Affix capture stance in the air.
pub const AFFIX_WINDOW: f32 = 0.20;
/// Tight timing threshold inside `AFFIX_WINDOW` for a Star Lock bonus.
pub const STAR_LOCK_WINDOW: f32 = 0.09;
/// Lockout penalty after a whiffed affix or rail clank.
pub const AFFIX_LOCKOUT_WHIFF: f32 = 0.55;
/// Extra lockout added when spamming affix during lockout.
pub const AFFIX_LOCKOUT_SPAM_ADD: f32 = 0.30;
pub const AFFIX_LOCKOUT_MAX: f32 = 0.90;
/// Lockout after intentionally dropping off a rail early (`u < RAIL_EARLY_LAUNCH_U`).
pub const AFFIX_LOCKOUT_EARLY_DROP: f32 = 0.35;

/// Minimum time on a rail before Right input can launch or drop off.
pub const RAIL_GRACE: f32 = 0.22;
/// Minimum time on a rail before Left input can Rail Pop Flip (prevents frame-1 accidental pops).
pub const RAIL_POP_GRACE: f32 = 0.14;
/// Minimum rail progress for a clean early tangent Rail Launch (below this drops off cleanly).
pub const RAIL_EARLY_LAUNCH_U: f32 = 0.48;
/// Final fraction of rail length (`u >= 0.68`) that triggers Super Lip Launch.
pub const RAIL_LIP_U: f32 = 0.68;

/// Minimum time skimming before an input can pop off the wave.
pub const SKIM_GRACE: f32 = 0.16;
/// Crest Sweet Spot window during a water skim.
pub const SKIM_CREST_START: f32 = 0.45;
pub const SKIM_CREST_END: f32 = 0.95;
/// Time-to-splash gate (seconds) for forgiving high-speed Water Skim capture.
pub const SKIM_TIME_WINDOW: f32 = 0.28;

/// Maximum unbanked combo multiplier.
pub const MAX_COMBO_MULT: f32 = 8.0;

/// Sky landmarks: altitude in metres, name, one-off bonus.
pub const LANDMARKS: [(f32, &str, u32); 4] = [
    (22.0, "Cloud deck", 500),
    (55.0, "Northern lights", 1500),
    (110.0, "The Moon", 4000),
    (175.0, "Santa's flight path", 10000),
];

/// Heat score needed for each medal: Bronze, Silver, Gold, Platinum.
pub const MEDAL_SCORES: [u32; 4] = [8_000, 32_000, 105_000, 195_000];

/// Default deterministic world seed.
pub const DEFAULT_SEED: u64 = 2026_1225;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Medal {
    None,
    Bronze,
    Silver,
    Gold,
    Platinum,
}

pub fn medal_for(score: u32) -> Medal {
    match MEDAL_SCORES.iter().filter(|&&s| score >= s).count() {
        0 => Medal::None,
        1 => Medal::Bronze,
        2 => Medal::Silver,
        3 => Medal::Gold,
        _ => Medal::Platinum,
    }
}

/// Binary split-screen player actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Left side: 360° flip / Rail Pop Flip / Wave Pop Flip / Breach Flip.
    Trick,
    /// Right side: Star Rail snap / Super Lip Launch / Water Skim snap / Crest Launch.
    Affix,
}

/// Immediate feedback category from [`SurfSim::tap`] so audio/UI stay silent on no-op taps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapOutcome {
    /// Tap was a no-op (e.g., underwater Right, grace window, already queued flip).
    Ignored,
    /// Tap meaningfully registered an action.
    Accepted,
    /// Tap hit lockout, spam stumble, or mid-flip rail clank.
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Sitting on the board waiting for the first tap.
    Ready,
    Heat,
    /// The clock has run out while airborne/rail/skim; the current line finishes on water contact.
    Final,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionState {
    Water,
    Air,
    Rail { rail_id: u32 },
    Skim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Clean,
    Sloppy,
    Flop,
}

/// A glowing scooped parabola Star Rail suspended in the polar sky.
#[derive(Clone, Copy, Debug)]
pub struct StarRail {
    pub id: u32,
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
    /// Negative bow creates an upward-scooping launch parabola (`[-3.2, -1.0]`).
    pub bow: f32,
    /// Altitude tier 0..=4 (Sea-Spray .. Santa's Golden Starway).
    pub tier: u8,
    pub ridden: bool,
}

impl StarRail {
    pub fn len(&self) -> f32 {
        (self.x1 - self.x0).max(0.1)
    }

    pub fn u_at(&self, x: f32) -> f32 {
        ((x - self.x0) / self.len()).clamp(0.0, 1.0)
    }

    pub fn y_at(&self, x: f32) -> f32 {
        let u = self.u_at(x);
        self.y0 + (self.y1 - self.y0) * u + 4.0 * self.bow * u * (1.0 - u)
    }

    /// dy/dx along the parabola at world x.
    pub fn slope_at(&self, x: f32) -> f32 {
        let u = self.u_at(x);
        let dy_du = (self.y1 - self.y0) + 4.0 * self.bow * (1.0 - 2.0 * u);
        dy_du / self.len()
    }

    /// Tangent angle at the upturned lip (`u = 1.0`).
    pub fn end_angle(&self) -> f32 {
        self.slope_at(self.x1).atan()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct JumpReport {
    pub pos: Vec2,
    pub apex: f32,
    pub air_time: f32,
    pub flips: u32,
    pub rails: u32,
    pub entry: Entry,
    /// Angle between nose and flight path at splashdown, radians.
    pub err: f32,
    /// Still mid-flip when the water arrived.
    pub still_spinning: bool,
    /// Banked points awarded on this splashdown (0 on flop).
    pub points: u32,
    /// Unbanked pot that was lost on a flop (0 otherwise).
    pub lost_points: u32,
    /// Speed gained (clean) or lost (negative) on entry.
    pub speed_change: f32,
    pub speed_after: f32,
    /// Clean dives in a row including this one.
    pub streak: u32,
    pub mult: f32,
    /// Height, tricks, entry: 0..=10 each.
    pub judges: [f32; 3],
}

#[derive(Clone, Copy, Debug)]
pub enum SurfEvent {
    Started,
    Launched {
        pos: Vec2,
        speed: f32,
    },
    BreachFlip {
        pos: Vec2,
    },
    Flip {
        count: u32,
    },
    RailSnap {
        pos: Vec2,
        tier: u8,
        tight: bool,
        points: u32,
    },
    RailPopFlip {
        pos: Vec2,
        points: u32,
    },
    RailLaunch {
        pos: Vec2,
        super_lip: bool,
        speed: f32,
        points: u32,
    },
    RailDrop {
        pos: Vec2,
    },
    RailClank {
        pos: Vec2,
    },
    SkimStart {
        pos: Vec2,
        consecutive: u32,
    },
    SkimLaunch {
        pos: Vec2,
        crest: bool,
        with_flip: bool,
        points: u32,
        speed: f32,
    },
    SkimWipeout {
        pos: Vec2,
        lost_points: u32,
    },
    AffixWhiff {
        pos: Vec2,
    },
    AffixLockout {
        pos: Vec2,
    },
    Landmark {
        index: usize,
    },
    Splashed(JumpReport),
    Hop {
        pos: Vec2,
        speed: f32,
    },
    Finished,
}

pub fn wrap_pi(a: f32) -> f32 {
    let mut a = (a + PI).rem_euclid(TAU) - PI;
    if a <= -PI {
        a += TAU;
    }
    a
}

#[derive(Clone, Debug)]
pub struct SurfSim {
    pub phase: Phase,
    pub motion: MotionState,
    pub pos: Vec2,
    pub vel: Vec2,
    /// Direction the board's nose points, radians.
    pub heading: f32,
    pub omega: f32,
    pub time_left: f32,
    pub score: u32,
    pub streak: u32,

    // Push-your-luck unbanked combo state.
    pub combo_pts: f32,
    pub combo_mult: f32,
    pub consecutive_skims: u32,
    pub last_entry_clean: bool,

    // Active jump / flip / affix state.
    pub air_time: f32,
    /// Peak altitude of the current airborne arc (reset on skim to enforce the >= 3.5 m guard).
    pub arc_apex: f32,
    /// Peak altitude across the entire unbanked line (reported in JumpReport & splash score).
    pub line_apex: f32,
    pub jump_flips: u32,
    pub jump_rails: u32,
    pub jump_skims: u32,
    pub flipping: bool,
    /// Progress of the current 360° backflip in `[0, TAU)`.
    pub flip_angle: f32,
    /// At most one buffered flip queued during the final portion of an active flip.
    pub queued_flip: bool,
    pub breach_flip_queued: bool,

    // Affix capture & anti-spam lockout state.
    pub affix_window: f32,
    pub affix_elapsed: f32,
    pub affix_lockout: f32,
    /// Pitch wobble from whiff / air-brake stumble, decays toward 0.
    pub wobble: f32,

    // Rail & Skim timers.
    pub rail_time: f32,
    pub rail_speed: f32,
    pub skim_time: f32,

    // Procedural Star Rails.
    pub rails: Vec<StarRail>,
    band_cursor: [f32; 5],
    next_rail_id: u32,
    rng: Rng,

    // Heat statistics.
    pub jumps: u32,
    pub clean_entries: u32,
    pub flops: u32,
    pub total_flips: u32,
    pub total_rails: u32,
    pub total_skims: u32,
    pub super_lips: u32,
    pub crest_launches: u32,
    pub rail_pops: u32,
    pub best_streak: u32,
    pub max_apex: f32,
    pub top_speed: f32,
    pub best_bank: u32,
    pub landmarks: [bool; LANDMARKS.len()],
    pub last_report: Option<JumpReport>,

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

    pub fn with_seed(seed: u64) -> Self {
        let mut sim = Self {
            phase: Phase::Ready,
            motion: MotionState::Water,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            heading: 0.0,
            omega: 0.0,
            time_left: HEAT_SECONDS,
            score: 0,
            streak: 0,
            combo_pts: 0.0,
            combo_mult: 1.0,
            consecutive_skims: 0,
            last_entry_clean: true,
            air_time: 0.0,
            arc_apex: 0.0,
            line_apex: 0.0,
            jump_flips: 0,
            jump_rails: 0,
            jump_skims: 0,
            flipping: false,
            flip_angle: 0.0,
            queued_flip: false,
            breach_flip_queued: false,
            affix_window: 0.0,
            affix_elapsed: 0.0,
            affix_lockout: 0.0,
            wobble: 0.0,
            rail_time: 0.0,
            rail_speed: 0.0,
            skim_time: 0.0,
            rails: Vec::with_capacity(64),
            band_cursor: [0.0; 5],
            next_rail_id: 1,
            rng: Rng::new(seed),
            jumps: 0,
            clean_entries: 0,
            flops: 0,
            total_flips: 0,
            total_rails: 0,
            total_skims: 0,
            super_lips: 0,
            crest_launches: 0,
            rail_pops: 0,
            best_streak: 0,
            max_apex: 0.0,
            top_speed: 0.0,
            best_bank: 0,
            landmarks: [false; LANDMARKS.len()],
            last_report: None,
            events: Vec::new(),
        };
        sim.seed_initial_rails();
        sim
    }

    fn seed_initial_rails(&mut self) {
        self.rails.clear();
        self.next_rail_id = 1;
        // Guaranteed Jump 1 reachable Band 0 Sea-Spray rail!
        // Jump 1 breaches around x≈11-12 m and arcs to apex ~6.0 m at x≈18-20 m.
        let id = self.alloc_rail_id();
        self.rails.push(StarRail {
            id,
            x0: 14.0,
            x1: 36.0,
            y0: 5.5,
            y1: 11.2,
            bow: -1.6,
            tier: 0,
            ridden: false,
        });
        self.band_cursor = [68.0, 56.0, 95.0, 140.0, 190.0];
        self.stream_rails();
    }

    fn alloc_rail_id(&mut self) -> u32 {
        let id = self.next_rail_id;
        self.next_rail_id = self.next_rail_id.wrapping_add(1).max(1);
        id
    }

    fn stream_rails(&mut self) {
        let active_id = match self.motion {
            MotionState::Rail { rail_id } => Some(rail_id),
            _ => None,
        };
        let prune_x = self.pos.x - 40.0;
        self.rails
            .retain(|r| r.x1 >= prune_x || active_id == Some(r.id));

        let horizon = self.pos.x + 340.0;
        for band in 0..5usize {
            while self.band_cursor[band] < horizon {
                let x0 = self.band_cursor[band];
                let (len, spacing, y0, rise_frac, bow) = match band {
                    0 => (
                        self.rng.range_f32(18.0, 25.0),
                        self.rng.range_f32(30.0, 42.0),
                        self.rng.range_f32(5.5, 9.2),
                        self.rng.range_f32(0.22, 0.34),
                        -self.rng.range_f32(1.2, 2.0),
                    ),
                    1 => (
                        self.rng.range_f32(26.0, 36.0),
                        self.rng.range_f32(52.0, 72.0),
                        self.rng.range_f32(18.0, 33.0),
                        self.rng.range_f32(0.24, 0.36),
                        -self.rng.range_f32(1.6, 2.6),
                    ),
                    2 => (
                        self.rng.range_f32(36.0, 50.0),
                        self.rng.range_f32(75.0, 100.0),
                        self.rng.range_f32(48.0, 74.0),
                        self.rng.range_f32(0.24, 0.38),
                        -self.rng.range_f32(2.0, 3.0),
                    ),
                    3 => (
                        self.rng.range_f32(44.0, 62.0),
                        self.rng.range_f32(100.0, 135.0),
                        self.rng.range_f32(95.0, 130.0),
                        self.rng.range_f32(0.25, 0.40),
                        -self.rng.range_f32(2.2, 3.2),
                    ),
                    _ => (
                        self.rng.range_f32(55.0, 75.0),
                        self.rng.range_f32(120.0, 160.0),
                        self.rng.range_f32(155.0, 188.0),
                        self.rng.range_f32(0.24, 0.38),
                        -self.rng.range_f32(2.4, 3.2),
                    ),
                };
                let x1 = x0 + len;
                let y1 = y0 + len * rise_frac;
                let id = self.alloc_rail_id();
                self.rails.push(StarRail {
                    id,
                    x0,
                    x1,
                    y0,
                    y1,
                    bow,
                    tier: band as u8,
                    ridden: false,
                });

                // Band 2 Aurora Ribbon: occasional 2-rail ascending cascade!
                if band == 2 && self.rng.next_f32() < 0.38 {
                    let gap = self.rng.range_f32(18.0, 30.0);
                    let len2 = self.rng.range_f32(34.0, 46.0);
                    let c_x0 = x1 + gap;
                    let c_y0 = (y1 + self.rng.range_f32(12.0, 20.0)).min(92.0);
                    let c_y1 = c_y0 + len2 * self.rng.range_f32(0.26, 0.38);
                    let c_bow = -self.rng.range_f32(2.0, 2.9);
                    let cid = self.alloc_rail_id();
                    self.rails.push(StarRail {
                        id: cid,
                        x0: c_x0,
                        x1: c_x0 + len2,
                        y0: c_y0,
                        y1: c_y1,
                        bow: c_bow,
                        tier: 2,
                        ridden: false,
                    });
                    self.band_cursor[band] = c_x0 + len2 + spacing;
                } else {
                    self.band_cursor[band] = x1 + spacing;
                }
            }
        }
    }

    /// Paddle out: the heat clock starts and the yeti duck-dives rightward.
    pub fn start(&mut self) {
        if self.phase != Phase::Ready {
            return;
        }
        self.phase = Phase::Heat;
        self.motion = MotionState::Water;
        self.heading = -1.14;
        self.vel = Vec2::from_angle(self.heading) * CRUISE;
        self.pos = Vec2::new(0.0, -0.05);
        self.last_entry_clean = true;
        self.events.push(SurfEvent::Started);
    }

    pub fn drain_events(&mut self) -> Vec<SurfEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn speed(&self) -> f32 {
        self.vel.length()
    }

    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Heat | Phase::Final)
    }

    pub fn in_air(&self) -> bool {
        self.motion == MotionState::Air
    }

    pub fn in_water(&self) -> bool {
        self.motion == MotionState::Water
    }

    pub fn on_rail(&self) -> bool {
        matches!(self.motion, MotionState::Rail { .. })
    }

    pub fn is_skimming(&self) -> bool {
        self.motion == MotionState::Skim
    }

    pub fn rail_by_id(&self, id: u32) -> Option<&StarRail> {
        self.rails.iter().find(|r| r.id == id)
    }

    pub fn current_rail(&self) -> Option<&StarRail> {
        match self.motion {
            MotionState::Rail { rail_id } => self.rail_by_id(rail_id),
            _ => None,
        }
    }

    pub fn rail_progress(&self) -> f32 {
        self.current_rail()
            .map(|r| r.u_at(self.pos.x))
            .unwrap_or(0.0)
    }

    /// Current unbanked pot value (`combo_pts * combo_mult`).
    pub fn unbanked_value(&self) -> u32 {
        (self.combo_pts * self.combo_mult).round() as u32
    }

    /// Maximum safe skim duration before Edge-Catch Wipeout; tightens on consecutive skims.
    pub fn max_skim_time(&self) -> f32 {
        match self.consecutive_skims {
            0 | 1 => 1.15,
            2 => 0.95,
            _ => 0.80,
        }
    }

    /// Angle between the board nose and the flight path right now, radians.
    pub fn align_err(&self) -> f32 {
        if self.vel.length_squared() < 1e-6 {
            return 0.0;
        }
        wrap_pi(self.vel.y.atan2(self.vel.x) - self.heading).abs()
    }

    /// True when mid-flip and too misaligned to snap onto a Star Rail or Skim.
    pub fn is_mid_flip_blocked(&self) -> bool {
        self.flipping && self.align_err() > 0.38
    }

    /// True in the final upward breach window under water where Left queues a Breach Flip.
    pub fn in_breach_window(&self) -> bool {
        self.motion == MotionState::Water && self.pos.y > -1.8 && self.vel.y > 0.0
    }

    /// True when on a Star Rail in the golden final-32% Super Lip Launch zone.
    pub fn in_rail_lip_zone(&self) -> bool {
        self.on_rail() && self.rail_time >= RAIL_GRACE && self.rail_progress() >= RAIL_LIP_U
    }

    /// True when skimming inside the golden Crest Sweet Spot.
    pub fn in_skim_crest_zone(&self) -> bool {
        self.is_skimming()
            && self.skim_time >= SKIM_CREST_START
            && self.skim_time <= SKIM_CREST_END.min(self.max_skim_time())
    }

    /// Seconds until the yeti hits `y = 0` on its current ballistic arc (0 if not in Air).
    pub fn time_to_splash(&self) -> f32 {
        if self.motion != MotionState::Air {
            return 0.0;
        }
        let vy = self.vel.y;
        let disc = vy * vy + 2.0 * GRAVITY * self.pos.y.max(0.0);
        (vy + disc.sqrt()) / GRAVITY
    }

    /// Vertical capture half-tolerance for snapping onto a Star Rail at current speed.
    pub fn rail_capture_tol(&self) -> f32 {
        2.6 + 0.03 * self.speed()
    }

    /// Vertical capture height above water for snapping into a Water Skim at current speed.
    pub fn skim_capture_height(&self) -> f32 {
        2.8 + 0.04 * self.speed()
    }

    /// Finds the closest un-ridden Star Rail currently inside capture bounds (ignoring lockout/flip).
    pub fn rail_in_capture_range(&self) -> Option<&StarRail> {
        if self.motion != MotionState::Air {
            return None;
        }
        let tol = self.rail_capture_tol();
        let mut best: Option<(&StarRail, f32)> = None;
        for rail in &self.rails {
            if rail.ridden {
                continue;
            }
            if self.pos.x >= rail.x0 - 1.5 && self.pos.x <= rail.x1 - 3.0 {
                let dist = (self.pos.y - rail.y_at(self.pos.x)).abs();
                if dist <= tol && best.map(|(_, d)| dist < d).unwrap_or(true) {
                    best = Some((rail, dist));
                }
            }
        }
        best.map(|(r, _)| r)
    }

    /// Returns the Star Rail that tapping `Action::Affix` right now would immediately snap onto.
    pub fn can_snap_rail_now(&self) -> Option<&StarRail> {
        if self.motion != MotionState::Air
            || self.phase == Phase::Final
            || self.affix_lockout > 0.0
            || self.is_mid_flip_blocked()
        {
            return None;
        }
        self.rail_in_capture_range()
    }

    /// True if tapping `Action::Affix` right now would snap into a Water Skim.
    pub fn can_snap_skim_now(&self) -> bool {
        if self.motion != MotionState::Air
            || self.phase == Phase::Final
            || self.affix_lockout > 0.0
            || self.is_mid_flip_blocked()
            || self.rail_in_capture_range().is_some()
        {
            return false;
        }
        self.vel.y < 0.0
            && self.arc_apex >= 3.5
            && self.pos.y >= 0.0
            && (self.time_to_splash() <= SKIM_TIME_WINDOW
                || self.pos.y <= self.skim_capture_height())
    }

    /// Process a discrete binary player tap (`Action::Trick` or `Action::Affix`).
    pub fn tap(&mut self, action: Action) -> TapOutcome {
        if !self.running() {
            return TapOutcome::Ignored;
        }
        match action {
            Action::Trick => self.handle_trick_tap(),
            Action::Affix => self.handle_affix_tap(),
        }
    }

    fn handle_trick_tap(&mut self) -> TapOutcome {
        match self.motion {
            MotionState::Water => {
                if self.in_breach_window() && !self.breach_flip_queued {
                    self.breach_flip_queued = true;
                    TapOutcome::Accepted
                } else {
                    TapOutcome::Ignored
                }
            }
            MotionState::Air => {
                if !self.flipping {
                    self.flipping = true;
                    self.flip_angle = 0.0;
                    self.queued_flip = false;
                    TapOutcome::Accepted
                } else if !self.queued_flip && self.flip_angle >= TAU * 0.55 {
                    // Accept at most 1 buffered flip in the final 45% of an active flip.
                    self.queued_flip = true;
                    TapOutcome::Accepted
                } else {
                    TapOutcome::Ignored
                }
            }
            MotionState::Rail { .. } => {
                if self.rail_time < RAIL_POP_GRACE {
                    return TapOutcome::Ignored;
                }
                // RAIL POP FLIP!
                let new_vx = (self.vel.x * 1.02).max(10.0);
                let mut new_vy = (self.vel.y + 9.5).max(14.5);
                if self.pos.y > 155.0 {
                    new_vy = new_vy.min(25.0);
                }
                let mut v = Vec2::new(new_vx, new_vy);
                if v.length() > MAX_SPEED {
                    v = v.normalize() * MAX_SPEED;
                }
                self.vel = v;
                self.motion = MotionState::Air;
                self.flipping = true;
                self.flip_angle = 0.0;
                self.queued_flip = false;
                self.affix_window = 0.0;
                self.affix_elapsed = 0.0;
                self.combo_pts += 220.0;
                self.combo_mult = (self.combo_mult + 0.5).min(MAX_COMBO_MULT);
                self.rail_pops += 1;
                self.events.push(SurfEvent::RailPopFlip {
                    pos: self.pos,
                    points: 220,
                });
                TapOutcome::Accepted
            }
            MotionState::Skim => {
                if self.skim_time < SKIM_GRACE {
                    return TapOutcome::Ignored;
                }
                self.launch_from_skim(true);
                TapOutcome::Accepted
            }
        }
    }

    fn handle_affix_tap(&mut self) -> TapOutcome {
        match self.motion {
            MotionState::Water => {
                // No-op underwater: does not pre-arm sky rails.
                TapOutcome::Ignored
            }
            MotionState::Air => {
                if self.phase == Phase::Final {
                    // Snapping is disabled during Final dive; ignore cleanly so player doesn't wobble.
                    return TapOutcome::Ignored;
                }
                if self.affix_lockout > 0.0 {
                    // Anti-spam lockout penalty + Air-Brake Stumble.
                    self.affix_lockout =
                        (self.affix_lockout + AFFIX_LOCKOUT_SPAM_ADD).min(AFFIX_LOCKOUT_MAX);
                    self.vel *= 0.94;
                    self.wobble = (self.wobble - 0.50).clamp(-0.78, 0.78);
                    self.events.push(SurfEvent::AffixLockout { pos: self.pos });
                    return TapOutcome::Blocked;
                }
                if self.affix_window > 0.0 {
                    if self.affix_elapsed <= 0.04 {
                        // Brief hardware/touch double-bounce debounce: ignore without resetting window.
                        return TapOutcome::Ignored;
                    }
                    // Mashing right while capture stance is already open triggers stumble lockout.
                    self.affix_window = 0.0;
                    self.affix_elapsed = 0.0;
                    self.affix_lockout = AFFIX_LOCKOUT_WHIFF;
                    self.vel *= 0.94;
                    self.wobble = (self.wobble - 0.50).clamp(-0.78, 0.78);
                    self.events.push(SurfEvent::AffixLockout { pos: self.pos });
                    return TapOutcome::Blocked;
                }
                self.affix_window = AFFIX_WINDOW;
                self.affix_elapsed = 0.0;
                if self.try_affix() {
                    TapOutcome::Blocked
                } else {
                    TapOutcome::Accepted
                }
            }
            MotionState::Rail { rail_id } => {
                if self.rail_time < RAIL_GRACE {
                    return TapOutcome::Ignored;
                }
                let Some(rail) = self.rail_by_id(rail_id).copied() else {
                    self.motion = MotionState::Air;
                    return TapOutcome::Ignored;
                };
                let u = rail.u_at(self.pos.x);
                if u >= RAIL_LIP_U {
                    // SUPER LIP LAUNCH!
                    let launch_angle = rail.end_angle().clamp(0.75, 1.15);
                    let new_speed = (self.rail_speed + 4.5).min(MAX_SPEED);
                    let mut v = Vec2::from_angle(launch_angle) * new_speed;
                    if self.pos.y > 155.0 && v.y > 25.0 {
                        v.y = 25.0;
                        v.x = (new_speed * new_speed - v.y * v.y).max(100.0).sqrt();
                    }
                    self.vel = v;
                    self.heading = self.vel.y.atan2(self.vel.x);
                    self.motion = MotionState::Air;
                    self.flipping = false;
                    self.queued_flip = false;
                    self.affix_window = 0.0;
                    self.affix_elapsed = 0.0;
                    self.combo_pts += 300.0;
                    self.combo_mult = (self.combo_mult + 0.5).min(MAX_COMBO_MULT);
                    self.super_lips += 1;
                    self.events.push(SurfEvent::RailLaunch {
                        pos: self.pos,
                        super_lip: true,
                        speed: self.vel.length(),
                        points: 300,
                    });
                    TapOutcome::Accepted
                } else if u >= RAIL_EARLY_LAUNCH_U {
                    // CLEAN EARLY TANGENT RAIL LAUNCH (no downward slam, no lockout!).
                    let launch_angle = rail.slope_at(self.pos.x).atan().clamp(0.42, 1.12);
                    let new_speed = (self.rail_speed + 1.5).min(MAX_SPEED);
                    let mut v = Vec2::from_angle(launch_angle) * new_speed;
                    if self.pos.y > 155.0 && v.y > 25.0 {
                        v.y = 25.0;
                        v.x = (new_speed * new_speed - v.y * v.y).max(100.0).sqrt();
                    }
                    self.vel = v;
                    self.heading = self.vel.y.atan2(self.vel.x);
                    self.motion = MotionState::Air;
                    self.flipping = false;
                    self.queued_flip = false;
                    self.affix_window = 0.0;
                    self.affix_elapsed = 0.0;
                    self.combo_pts += 80.0;
                    self.events.push(SurfEvent::RailLaunch {
                        pos: self.pos,
                        super_lip: false,
                        speed: self.vel.length(),
                        points: 80,
                    });
                    TapOutcome::Accepted
                } else {
                    // INTENTIONAL EARLY DROP-OFF (u < 0.48): gentle release with brief cooldown.
                    self.vel = Vec2::new(self.vel.x, self.vel.y.min(0.0));
                    self.heading = self.vel.y.atan2(self.vel.x);
                    self.motion = MotionState::Air;
                    self.affix_lockout = AFFIX_LOCKOUT_EARLY_DROP;
                    self.events.push(SurfEvent::RailDrop { pos: self.pos });
                    TapOutcome::Accepted
                }
            }
            MotionState::Skim => {
                if self.skim_time < SKIM_GRACE {
                    return TapOutcome::Ignored;
                }
                self.launch_from_skim(false);
                TapOutcome::Accepted
            }
        }
    }

    fn launch_from_skim(&mut self, with_flip: bool) {
        let crest = self.in_skim_crest_zone();
        let spd = self.vel.length();
        let (boost, pts, angle) = if crest {
            self.combo_mult = (self.combo_mult + 1.0).min(MAX_COMBO_MULT);
            self.crest_launches += 1;
            (8.0, 350u32, 1.08)
        } else if with_flip {
            (2.0, 120u32, 0.96)
        } else {
            (2.0, 60u32, 0.98)
        };
        // Guard against bare micro-skim farming (3rd+ consecutive skim without diving or railing).
        let farm_diminished = self.consecutive_skims > 2 && !crest;
        let pts = if farm_diminished { 0 } else { pts };
        let new_speed = (spd + boost).min(MAX_SPEED);
        self.vel = Vec2::from_angle(angle) * new_speed;
        self.heading = angle;
        self.pos.y = 0.12;
        self.motion = MotionState::Air;
        self.arc_apex = 0.12;
        self.air_time = 0.0;
        self.affix_window = 0.0;
        self.affix_elapsed = 0.0;
        self.combo_pts += pts as f32;
        if with_flip {
            self.flipping = true;
            self.flip_angle = 0.0;
            self.queued_flip = false;
        } else {
            self.flipping = false;
            self.flip_angle = 0.0;
            self.queued_flip = false;
        }
        self.events.push(SurfEvent::SkimLaunch {
            pos: self.pos,
            crest,
            with_flip,
            points: pts,
            speed: new_speed,
        });
    }

    /// Attempts to snap onto a Star Rail or Water Skim; returns `true` if a mid-flip clank occurred.
    fn try_affix(&mut self) -> bool {
        if self.motion != MotionState::Air || self.affix_window <= 0.0 {
            return false;
        }
        let speed = self.speed();

        // Check mid-flip block first: tapping near a Star Rail while mid-flip clanks!
        if self.is_mid_flip_blocked() {
            if self.phase != Phase::Final && self.rail_in_capture_range().is_some() {
                self.affix_window = 0.0;
                self.affix_elapsed = 0.0;
                self.affix_lockout = AFFIX_LOCKOUT_WHIFF;
                self.vel *= 0.94;
                self.wobble = (self.wobble + 0.30).clamp(-0.78, 0.78);
                self.events.push(SurfEvent::RailClank { pos: self.pos });
                return true;
            }
            return false;
        }

        // 1. Star Rail Snap (disabled in Final phase so the heat finishes cleanly on water contact).
        if self.phase != Phase::Final {
            if let Some(rail) = self.rail_in_capture_range().copied() {
                let rail_id = rail.id;
                if let Some(r) = self.rails.iter_mut().find(|r| r.id == rail_id) {
                    r.ridden = true;
                }
                let rail_x = self.pos.x.clamp(rail.x0, (rail.x1 - 2.5).max(rail.x0));
                let rail_y = rail.y_at(rail_x);
                let tight = self.affix_elapsed <= STAR_LOCK_WINDOW;
                let boost = if tight { 4.5 } else { 2.0 };
                let pts = if tight { 280u32 } else { 150u32 };
                let new_speed = (speed.max(CRUISE + 4.0) + boost).min(MAX_SPEED);
                let slope = rail.slope_at(rail_x);

                self.motion = MotionState::Rail { rail_id };
                self.pos = Vec2::new(rail_x, rail_y);
                self.heading = slope.atan();
                self.rail_speed = new_speed;
                self.vel = Vec2::from_angle(self.heading) * new_speed;
                self.rail_time = 0.0;
                self.flipping = false;
                self.flip_angle = 0.0;
                self.queued_flip = false;
                self.affix_window = 0.0;
                self.affix_elapsed = 0.0;
                self.wobble = 0.0;

                self.combo_pts += pts as f32;
                self.combo_mult = (self.combo_mult + 0.5).min(MAX_COMBO_MULT);
                self.consecutive_skims = 0;
                self.jump_rails += 1;
                self.total_rails += 1;
                self.arc_apex = self.arc_apex.max(self.pos.y);
                self.line_apex = self.line_apex.max(self.pos.y);
                self.max_apex = self.max_apex.max(self.pos.y);
                self.check_landmarks();

                self.events.push(SurfEvent::RailSnap {
                    pos: self.pos,
                    tier: rail.tier,
                    tight,
                    points: pts,
                });
                return false;
            }
        }

        // 2. Water Skim Snap (disabled in Final phase so the heat always terminates cleanly).
        if self.phase != Phase::Final
            && self.vel.y < 0.0
            && self.arc_apex >= 3.5
            && self.pos.y >= 0.0
            && (self.time_to_splash() <= SKIM_TIME_WINDOW
                || self.pos.y <= self.skim_capture_height())
        {
            // Convert descent kinetic energy into hydroplane glide!
            let skim_speed = (speed * 0.88 + 3.5).clamp(CRUISE + 2.0, MAX_SPEED);
            self.motion = MotionState::Skim;
            self.pos.y = 0.05;
            self.heading = 0.0;
            self.vel = Vec2::new(skim_speed, 0.0);
            self.skim_time = 0.0;
            self.flipping = false;
            self.flip_angle = 0.0;
            self.queued_flip = false;
            self.affix_window = 0.0;
            self.affix_elapsed = 0.0;
            self.wobble = 0.0;
            self.consecutive_skims += 1;
            self.jump_skims += 1;
            self.total_skims += 1;
            if self.consecutive_skims <= 2 {
                self.combo_pts += 100.0;
                self.combo_mult = (self.combo_mult + 0.5).min(MAX_COMBO_MULT);
            }
            self.events.push(SurfEvent::SkimStart {
                pos: self.pos,
                consecutive: self.consecutive_skims,
            });
        }
        false
    }

    pub fn step(&mut self, dt: f32) {
        if !self.running() {
            return;
        }
        if self.phase == Phase::Heat {
            self.time_left -= dt;
            if self.time_left <= 0.0 {
                self.time_left = 0.0;
                if self.motion != MotionState::Water {
                    self.phase = Phase::Final;
                    self.affix_window = 0.0;
                    self.affix_elapsed = 0.0;
                } else {
                    self.finish();
                    return;
                }
            }
        }

        if self.affix_lockout > 0.0 {
            self.affix_lockout = (self.affix_lockout - dt).max(0.0);
        }
        self.wobble *= (-7.0 * dt).exp();

        match self.motion {
            MotionState::Water => self.step_water(dt),
            MotionState::Air => self.step_air(dt),
            MotionState::Rail { rail_id } => self.step_rail(dt, rail_id),
            MotionState::Skim => self.step_skim(dt),
        }

        self.stream_rails();
        self.top_speed = self.top_speed.max(self.speed());
    }

    fn finish(&mut self) {
        self.phase = Phase::Done;
        self.events.push(SurfEvent::Finished);
    }

    fn check_landmarks(&mut self) {
        for (i, (alt, _, bonus)) in LANDMARKS.iter().enumerate() {
            if !self.landmarks[i] && self.pos.y >= *alt {
                self.landmarks[i] = true;
                self.score += bonus;
                self.events.push(SurfEvent::Landmark { index: i });
            }
        }
    }

    fn apply_soft_speed_cap(speed: f32, dt: f32) -> f32 {
        let mut s = speed;
        if s > SOFT_DRAG_SPEED {
            let excess = s - SOFT_DRAG_SPEED;
            s -= 0.28 * excess * dt;
        }
        s.min(MAX_SPEED)
    }

    fn step_water(&mut self, dt: f32) {
        let mut speed = self.vel.length();
        if speed < CRUISE {
            speed = (speed + WATER_THRUST * dt).min(CRUISE);
        } else {
            let drag = WATER_DRAG_BASE + WATER_DRAG_PER_SPEED * (speed - CRUISE);
            speed = (speed - drag * dt).max(CRUISE);
        }

        let depth = (-self.pos.y).max(0.0);
        let target_exit = if self.last_entry_clean {
            EXIT_ANGLE_CLEAN
        } else {
            EXIT_ANGLE_SLOPPY
        };
        let buoyancy_rate = (0.95 + 1.45 * depth.sqrt()) * (speed / CRUISE).powf(0.40);
        let to_exit = (target_exit - self.heading).max(0.0);
        self.omega = buoyancy_rate.min(to_exit * 5.5).clamp(0.0, 5.2);
        self.heading += self.omega * dt;

        self.vel = Vec2::from_angle(self.heading) * speed;
        self.pos += self.vel * dt;

        if self.pos.y > 0.0 && self.vel.y > 0.0 {
            self.motion = MotionState::Air;
            self.air_time = 0.0;
            self.arc_apex = self.pos.y;
            self.line_apex = self.pos.y;
            self.jump_flips = 0;
            self.jump_rails = 0;
            self.jump_skims = 0;
            self.flipping = false;
            self.flip_angle = 0.0;
            self.queued_flip = false;
            self.affix_window = 0.0;
            self.affix_elapsed = 0.0;
            self.wobble = 0.0;
            self.events.push(SurfEvent::Launched {
                pos: self.pos,
                speed,
            });
            if self.breach_flip_queued {
                self.breach_flip_queued = false;
                self.flipping = true;
                self.flip_angle = 0.0;
                self.combo_pts += 120.0;
                self.events.push(SurfEvent::BreachFlip { pos: self.pos });
            }
        } else if self.pos.y > 0.0 {
            self.pos.y = 0.0;
        }
    }

    fn step_air(&mut self, dt: f32) {
        // Gentle thin-atmosphere upper gravity above 182 m so Band 4 Super Lips crest dramatically
        // over Santa's Flight Path (~185–205 m) and arc smoothly back into the upper rail bands.
        let upper_g = if self.pos.y > 182.0 {
            ((self.pos.y - 182.0) * 1.45).min(36.0)
        } else {
            0.0
        };
        self.vel.y -= (GRAVITY + upper_g) * dt;
        // Soft high-speed drag above SOFT_DRAG_SPEED.
        let spd = self.vel.length();
        if spd > SOFT_DRAG_SPEED {
            let new_spd = Self::apply_soft_speed_cap(spd, dt);
            self.vel *= new_spd / spd;
        }
        // Always rightward flow safeguard.
        if self.vel.x < 4.0 {
            self.vel.x = 4.0;
        }

        self.pos += self.vel * dt;
        self.air_time += dt;
        self.arc_apex = self.arc_apex.max(self.pos.y);
        self.line_apex = self.line_apex.max(self.pos.y);
        self.max_apex = self.max_apex.max(self.pos.y);

        let path = self.vel.y.atan2(self.vel.x);
        if self.flipping {
            self.omega = AIR_SPIN;
            self.flip_angle += AIR_SPIN * dt;
            if self.flip_angle >= TAU {
                self.jump_flips += 1;
                self.total_flips += 1;
                let pts = 95 + 15 * self.jump_flips.min(6);
                self.combo_pts += pts as f32;
                self.events.push(SurfEvent::Flip {
                    count: self.jump_flips,
                });
                if self.queued_flip {
                    self.queued_flip = false;
                    self.flip_angle -= TAU;
                } else {
                    self.flipping = false;
                    self.flip_angle = 0.0;
                }
            }
            self.heading = path + self.flip_angle + self.wobble;
        } else {
            let target = path + self.wobble;
            let diff = wrap_pi(target - self.heading);
            self.omega = (diff * 14.0).clamp(-SETTLE, SETTLE);
            self.heading += self.omega * dt;
        }

        self.check_landmarks();

        // Active Affix capture stance ticks and checks Star Rail / Water Skim snaps.
        if self.affix_window > 0.0 {
            self.affix_elapsed += dt;
            self.affix_window -= dt;
            let clanked = self.try_affix();
            if self.motion != MotionState::Air {
                return;
            }
            if !clanked && self.affix_window <= 0.0 {
                self.affix_window = 0.0;
                self.affix_elapsed = 0.0;
                self.affix_lockout = AFFIX_LOCKOUT_WHIFF;
                self.wobble = (self.wobble + 0.25).clamp(-0.78, 0.78);
                self.events.push(SurfEvent::AffixWhiff { pos: self.pos });
            }
        }

        if self.pos.y <= 0.0 && self.vel.y < 0.0 {
            self.splash();
        }
    }

    fn step_rail(&mut self, dt: f32, rail_id: u32) {
        let Some(rail) = self.rail_by_id(rail_id).copied() else {
            self.motion = MotionState::Air;
            return;
        };
        self.rail_time += dt;

        // Accelerating starlight grind along the parabolic rail!
        let accel = 4.0 + 1.2 * rail.tier as f32;
        self.rail_speed = Self::apply_soft_speed_cap(self.rail_speed + accel * dt, dt);

        let slope = rail.slope_at(self.pos.x);
        let cos_a = 1.0 / (1.0 + slope * slope).sqrt();
        self.pos.x += self.rail_speed * cos_a * dt;

        if self.pos.x >= rail.x1 {
            self.pos.x = rail.x1;
            self.pos.y = rail.y1;
            let launch_angle = rail.end_angle().clamp(0.65, 1.12);
            let new_speed = (self.rail_speed + 2.0).min(MAX_SPEED);
            let mut v = Vec2::from_angle(launch_angle) * new_speed;
            if self.pos.y > 155.0 && v.y > 25.0 {
                v.y = 25.0;
                v.x = (new_speed * new_speed - v.y * v.y).max(100.0).sqrt();
            }
            self.vel = v;
            self.heading = self.vel.y.atan2(self.vel.x);
            self.motion = MotionState::Air;
            self.combo_pts += 120.0;
            self.events.push(SurfEvent::RailLaunch {
                pos: self.pos,
                super_lip: false,
                speed: self.vel.length(),
                points: 120,
            });
            return;
        }

        self.pos.y = rail.y_at(self.pos.x);
        let new_slope = rail.slope_at(self.pos.x);
        self.heading = new_slope.atan();
        self.vel = Vec2::from_angle(self.heading) * self.rail_speed;
        self.arc_apex = self.arc_apex.max(self.pos.y);
        self.line_apex = self.line_apex.max(self.pos.y);
        self.max_apex = self.max_apex.max(self.pos.y);
        self.combo_pts += (140.0 + 40.0 * rail.tier as f32) * dt;
        self.check_landmarks();
    }

    fn step_skim(&mut self, dt: f32) {
        self.skim_time += dt;
        let spd = (self.vel.length() - 2.2 * dt).max(CRUISE);
        self.vel = Vec2::new(spd, 0.0);
        self.pos.x += spd * dt;
        self.pos.y = 0.05;
        self.heading = 0.03 * (self.skim_time * 12.0).sin();
        if self.consecutive_skims <= 2 {
            self.combo_pts += 75.0 * dt;
        }

        if self.skim_time >= self.max_skim_time() {
            // EDGE-CATCH WIPEOUT!
            let lost = self.unbanked_value();
            self.combo_pts = 0.0;
            self.combo_mult = 1.0;
            self.consecutive_skims = 0;
            self.jump_skims = 0;
            self.streak = 0;
            self.flops += 1;
            self.last_entry_clean = false;

            let new_speed = (spd * 0.55).max(CRUISE * 0.80);
            self.motion = MotionState::Water;
            self.pos.y = -0.05;
            self.heading = -0.95;
            self.vel = Vec2::from_angle(self.heading) * new_speed;
            self.events.push(SurfEvent::SkimWipeout {
                pos: self.pos,
                lost_points: lost,
            });
            if self.phase == Phase::Final {
                self.finish();
            }
        }
    }

    fn splash(&mut self) {
        self.motion = MotionState::Water;
        self.pos.y = -0.05;
        self.affix_window = 0.0;
        self.affix_elapsed = 0.0;
        self.breach_flip_queued = false;

        let speed = self.vel.length();
        let path = self.vel.y.atan2(self.vel.x);

        if self.air_time < MIN_JUDGED_AIR && self.combo_pts <= 0.0 {
            self.flipping = false;
            self.queued_flip = false;
            self.flip_angle = 0.0;
            self.heading = path.clamp(-1.20, -0.82);
            self.vel = Vec2::from_angle(self.heading) * speed.max(CRUISE);
            self.events.push(SurfEvent::Hop {
                pos: self.pos,
                speed,
            });
            if self.phase == Phase::Final {
                self.finish();
            }
            return;
        }

        // Fair landing forgiveness: if a flip is within FLIP_FINISH_FORGIVE of full 360°, finish it cleanly!
        if self.flipping && self.flip_angle >= TAU - FLIP_FINISH_FORGIVE {
            self.flipping = false;
            self.queued_flip = false;
            self.flip_angle = 0.0;
            self.heading = path + self.wobble;
            self.jump_flips += 1;
            self.total_flips += 1;
            let pts = 95 + 15 * self.jump_flips.min(6);
            self.combo_pts += pts as f32;
            self.events.push(SurfEvent::Flip {
                count: self.jump_flips,
            });
        }

        let err = wrap_pi(path - self.heading).abs();
        let still_spinning = std::mem::take(&mut self.flipping);
        self.queued_flip = false;
        self.flip_angle = 0.0;
        self.wobble = 0.0;

        let entry = if !still_spinning && err < CLEAN_ERR {
            Entry::Clean
        } else if !still_spinning && err < FLOP_ERR {
            Entry::Sloppy
        } else {
            Entry::Flop
        };

        // Add modest altitude score for this unbanked line into the pot before resolution.
        self.combo_pts += self.line_apex * 8.0;
        let pot_pts = self.combo_pts;
        let pot_mult = self.combo_mult;
        let flips = self.jump_flips;
        let rails = self.jump_rails;
        let skims = self.jump_skims;
        let zero_trick_dive = flips == 0 && rails == 0 && skims == 0;
        let meaningful_combo = pot_pts >= 500.0 || flips >= 1 || rails >= 1 || skims >= 1;

        let (new_speed, banked, lost_points, report_mult) = match entry {
            Entry::Clean => {
                self.clean_entries += 1;
                self.last_entry_clean = true;
                let boost = (1.4 + 0.45 * flips as f32).min(3.5);
                let spd_after = if zero_trick_dive {
                    (speed + boost).min(CRUISE + 2.0)
                } else {
                    (speed + boost).min(MAX_SPEED)
                };
                if meaningful_combo {
                    self.streak += 1;
                    let streak_bonus = 1.0 + 0.12 * self.streak.min(5) as f32;
                    let pts = (pot_pts * pot_mult * streak_bonus).round() as u32;
                    (spd_after, pts, 0, pot_mult)
                } else {
                    self.streak = 0;
                    let pts = (pot_pts * pot_mult).round() as u32;
                    (spd_after, pts, 0, pot_mult)
                }
            }
            Entry::Sloppy => {
                self.streak = 0;
                self.last_entry_clean = false;
                let spd_after = (speed * 0.75).max(CRUISE * 0.85);
                let pts = (pot_pts * 0.40).round() as u32;
                (spd_after, pts, 0, 1.0)
            }
            Entry::Flop => {
                self.streak = 0;
                self.flops += 1;
                self.last_entry_clean = false;
                let spd_after = (speed * 0.55).max(CRUISE * 0.80);
                let lost = (pot_pts * pot_mult).round() as u32;
                (spd_after, 0, lost, 0.0)
            }
        };

        // Reset unbanked combo on water dive; carry Clean Bank Streak momentum floor into next line.
        self.combo_pts = 0.0;
        self.combo_mult = 1.0 + 0.25 * self.streak.min(4) as f32;
        self.consecutive_skims = 0;
        self.jump_skims = 0;

        // Smoothly duck heading into guaranteed dive band [-1.20, -0.82] rad.
        let min_duck = if self.last_entry_clean { -1.10 } else { -0.92 };
        self.heading = path.clamp(-1.20, min_duck);
        self.vel = Vec2::from_angle(self.heading) * new_speed;

        self.score += banked;
        self.jumps += 1;
        self.best_streak = self.best_streak.max(self.streak);
        self.max_apex = self.max_apex.max(self.line_apex);
        self.best_bank = self.best_bank.max(banked);

        let possible = (((self.air_time - 0.35) / FLIP_TIME).floor()).max(1.0);
        let judges = [
            (1.5 + 2.1 * (1.0 + self.line_apex / 3.0).ln()).clamp(0.0, 10.0),
            if flips == 0 && rails == 0 && self.air_time < 1.2 {
                5.0
            } else {
                (10.0 * (flips as f32 + rails as f32 * 1.5) / possible).clamp(0.0, 10.0)
            },
            match entry {
                Entry::Clean => 10.0 - 3.5 * err / CLEAN_ERR,
                Entry::Sloppy => {
                    5.5 - 2.5 * ((err - CLEAN_ERR) / (FLOP_ERR - CLEAN_ERR)).max(0.0)
                }
                Entry::Flop => 0.5,
            },
        ];

        let report = JumpReport {
            pos: self.pos,
            apex: self.line_apex,
            air_time: self.air_time,
            flips,
            rails,
            entry,
            err,
            still_spinning,
            points: banked,
            lost_points,
            speed_change: new_speed - speed,
            speed_after: new_speed,
            streak: self.streak,
            mult: report_mult,
            judges,
        };
        self.last_report = Some(report);
        self.events.push(SurfEvent::Splashed(report));
        if self.phase == Phase::Final {
            self.finish();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 120.0;

    fn started() -> SurfSim {
        let mut sim = SurfSim::new();
        sim.start();
        sim.drain_events();
        sim
    }

    fn run_until_air(sim: &mut SurfSim) {
        for _ in 0..(10.0 / DT) as usize {
            if sim.in_air() {
                return;
            }
            sim.step(DT);
        }
        panic!("never breached water");
    }

    fn run_until_water(sim: &mut SurfSim) -> JumpReport {
        for _ in 0..(30.0 / DT) as usize {
            sim.step(DT);
            if sim.in_water() {
                return sim.last_report.expect("expected jump report");
            }
        }
        panic!("never returned to water");
    }

    #[test]
    fn nothing_moves_before_start() {
        let mut sim = SurfSim::new();
        for _ in 0..300 {
            sim.tap(Action::Trick);
            sim.tap(Action::Affix);
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Ready);
        assert_eq!(sim.pos, Vec2::ZERO);
        assert_eq!(sim.time_left, HEAT_SECONDS);
    }

    #[test]
    fn automatic_water_carving_yields_standard_airborneness_without_creep() {
        let mut sim = started();
        let mut apexes = Vec::new();
        let mut air_times = Vec::new();
        while sim.time_left > 15.0 {
            run_until_air(&mut sim);
            assert!(sim.vel.x > 0.0, "always rightward flow");
            let r = run_until_water(&mut sim);
            assert_eq!(r.entry, Entry::Clean);
            assert_eq!(r.flips, 0);
            apexes.push(r.apex);
            air_times.push(r.air_time);
        }
        let settled_apex = *apexes.last().unwrap();
        let settled_air = *air_times.last().unwrap();
        assert!(
            (5.8..=7.8).contains(&settled_apex),
            "expected settled apex 5.8..=7.8 m, got {settled_apex:.2} (all: {apexes:?})"
        );
        assert!(
            (1.75..=2.20).contains(&settled_air),
            "expected settled air_time 1.75..=2.20 s, got {settled_air:.2}"
        );
        assert!(
            sim.top_speed <= CRUISE + 2.5,
            "hands-off top speed crept to {}",
            sim.top_speed
        );
    }

    #[test]
    fn jump_one_guaranteed_star_rail_is_reachable() {
        let mut sim = started();
        run_until_air(&mut sim);
        let mut snapped = false;
        for _ in 0..(5.0 / DT) as usize {
            if sim.can_snap_rail_now().is_some() {
                sim.tap(Action::Affix);
                snapped = sim.on_rail();
                break;
            }
            sim.step(DT);
            if sim.in_water() {
                break;
            }
        }
        assert!(snapped, "Jump 1 must reach the guaranteed Band 0 Star Rail");
        assert!(sim.combo_mult >= 1.5);
    }

    #[test]
    fn quantized_flip_allows_at_most_one_active_and_one_buffered() {
        let mut sim = started();
        run_until_air(&mut sim);
        // Mash Trick 10 times right after launch.
        for _ in 0..10 {
            sim.tap(Action::Trick);
        }
        assert!(sim.flipping);
        assert!(!sim.queued_flip, "early mash must not queue extra flips");
        // Advance into final 40% of active flip.
        while sim.flip_angle < TAU * 0.65 {
            sim.step(DT);
        }
        for _ in 0..5 {
            sim.tap(Action::Trick);
        }
        assert!(sim.queued_flip, "single buffer accepted in final 40%");
        let r = run_until_water(&mut sim);
        assert_eq!(r.flips, 2, "only 1 active + 1 buffered flip should run");
        assert_eq!(r.entry, Entry::Clean, "err {}", r.err);
    }

    #[test]
    fn rail_super_lip_and_rail_pop_flip_work() {
        // Test Super Lip Launch.
        let mut sim = started();
        run_until_air(&mut sim);
        while sim.can_snap_rail_now().is_none() {
            sim.step(DT);
        }
        sim.tap(Action::Affix);
        assert!(sim.on_rail());
        while !sim.in_rail_lip_zone() {
            sim.step(DT);
        }
        let spd_before = sim.rail_speed;
        sim.tap(Action::Affix);
        assert!(sim.in_air());
        assert!(sim.speed() >= spd_before + 4.0);
        assert_eq!(sim.super_lips, 1);

        // Test Rail Pop Flip (after RAIL_POP_GRACE = 0.14 s).
        let mut sim2 = started();
        run_until_air(&mut sim2);
        while sim2.can_snap_rail_now().is_none() {
            sim2.step(DT);
        }
        sim2.tap(Action::Affix);
        assert!(sim2.on_rail());
        for _ in 0..24 {
            sim2.step(DT);
        }
        sim2.tap(Action::Trick);
        assert!(sim2.in_air());
        assert!(sim2.flipping);
        assert!(sim2.vel.y >= 14.0);
        assert_eq!(sim2.rail_pops, 1);

        // Test clean early tangent Rail Launch (0.48 <= u < RAIL_LIP_U): no slam, no lockout.
        let mut sim3 = started();
        run_until_air(&mut sim3);
        while sim3.can_snap_rail_now().is_none() {
            sim3.step(DT);
        }
        sim3.tap(Action::Affix);
        assert!(sim3.on_rail());
        while sim3.rail_time < RAIL_GRACE || sim3.rail_progress() < RAIL_EARLY_LAUNCH_U {
            sim3.step(DT);
        }
        assert!(sim3.rail_progress() < RAIL_LIP_U);
        let spd3 = sim3.rail_speed;
        assert_eq!(sim3.tap(Action::Affix), TapOutcome::Accepted);
        assert!(sim3.in_air());
        assert!(sim3.vel.y > 0.0, "early tangent launch must not slam downward");
        assert_eq!(sim3.affix_lockout, 0.0, "early tangent launch must not lock out");
        assert!(sim3.speed() >= spd3 + 1.0);
    }

    #[test]
    fn water_skim_crest_boost_and_edge_catch_wipeout() {
        let mut sim = started();
        run_until_air(&mut sim);
        // Wait for descent into skim zone.
        while !sim.can_snap_skim_now() {
            sim.step(DT);
            assert!(!sim.in_water(), "missed skim zone");
        }
        sim.tap(Action::Affix);
        assert!(sim.is_skimming());
        let mut sim_wipe = sim.clone();

        // Branch 1: Crest Launch.
        while !sim.in_skim_crest_zone() {
            sim.step(DT);
        }
        let spd = sim.speed();
        let mult_before = sim.combo_mult;
        sim.tap(Action::Affix);
        assert!(sim.in_air());
        assert!(sim.speed() >= spd + 7.5);
        assert!(sim.combo_mult >= (mult_before + 0.99).min(MAX_COMBO_MULT));
        assert_eq!(sim.crest_launches, 1);

        // Branch 2: Overhold into Edge-Catch Wipeout.
        for _ in 0..(2.0 / DT) as usize {
            sim_wipe.step(DT);
            if sim_wipe.in_water() {
                break;
            }
        }
        assert!(sim_wipe.in_water());
        assert_eq!(sim_wipe.combo_pts, 0.0);
        assert_eq!(sim_wipe.combo_mult, 1.0);
        assert!(
            sim_wipe
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::SkimWipeout { .. }))
        );
    }

    #[test]
    fn affix_whiff_triggers_lockout_and_spam_stumbles() {
        let mut sim = started();
        run_until_air(&mut sim);
        // Launch straight up high away from rails and water.
        sim.pos = Vec2::new(0.0, 40.0);
        sim.vel = Vec2::new(15.0, 12.0);
        sim.tap(Action::Affix);
        assert!(sim.affix_window > 0.0);
        // Wait for window to expire.
        for _ in 0..(0.25 / DT) as usize {
            sim.step(DT);
        }
        assert!(sim.affix_lockout > 0.4, "lockout {}", sim.affix_lockout);
        let spd = sim.speed();
        let lock = sim.affix_lockout;
        assert_eq!(sim.tap(Action::Affix), TapOutcome::Blocked);
        assert!(sim.affix_lockout > lock);
        assert!(sim.speed() < spd * 0.96);
    }

    #[test]
    fn breach_flip_fires_only_in_breach_window() {
        let mut sim = started();
        // Deep underwater: ignored.
        for _ in 0..25 {
            sim.step(DT);
        }
        assert!(!sim.in_breach_window());
        assert_eq!(sim.tap(Action::Trick), TapOutcome::Ignored);
        assert!(!sim.breach_flip_queued);

        while !sim.in_breach_window() {
            sim.step(DT);
        }
        assert_eq!(sim.tap(Action::Trick), TapOutcome::Accepted);
        assert!(sim.breach_flip_queued);
        run_until_air(&mut sim);
        assert!(sim.flipping);
        assert!(
            sim.drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::BreachFlip { .. }))
        );
    }

    #[test]
    fn landmarks_pay_once_and_clock_lets_final_line_finish() {
        let mut sim = started();
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(0.0, 1.0);
        sim.vel = Vec2::new(14.0, 46.0);
        sim.heading = sim.vel.y.atan2(sim.vel.x);
        sim.air_time = 0.5;
        sim.time_left = 0.2;

        for _ in 0..60 {
            sim.step(DT);
        }
        assert_eq!(sim.phase, Phase::Final);
        let r = run_until_water(&mut sim);
        assert_eq!(sim.phase, Phase::Done);
        assert!(sim.landmarks[0] && sim.landmarks[1] && !sim.landmarks[2]);
        assert!(r.points > 0);
        let expected_bonus = LANDMARKS[0].2 + LANDMARKS[1].2;
        assert_eq!(sim.score, expected_bonus + r.points);
    }

    #[test]
    fn phase_final_matrix() {
        // (a) Clock expires while on a Star Rail -> Final -> finishes cleanly on water splash.
        let mut sim_rail = started();
        run_until_air(&mut sim_rail);
        while sim_rail.can_snap_rail_now().is_none() {
            sim_rail.step(DT);
        }
        sim_rail.tap(Action::Affix);
        assert!(sim_rail.on_rail());
        sim_rail.time_left = 0.05;
        for _ in 0..15 {
            sim_rail.step(DT);
        }
        assert_eq!(sim_rail.phase, Phase::Final);
        let score_before = sim_rail.score;
        let r = run_until_water(&mut sim_rail);
        assert_eq!(sim_rail.phase, Phase::Done);
        assert_eq!(r.entry, Entry::Clean);
        assert!(r.points > 0 && sim_rail.score > score_before);

        // (b1) Clock expires while Skimming -> Crest Launch -> Splash banks pot -> Done.
        let mut sim_skim_ok = started();
        run_until_air(&mut sim_skim_ok);
        while !sim_skim_ok.can_snap_skim_now() {
            sim_skim_ok.step(DT);
        }
        sim_skim_ok.tap(Action::Affix);
        assert!(sim_skim_ok.is_skimming());
        sim_skim_ok.time_left = 0.05;
        let mut sim_skim_wipe = sim_skim_ok.clone();

        while !sim_skim_ok.in_skim_crest_zone() {
            sim_skim_ok.step(DT);
        }
        assert_eq!(sim_skim_ok.phase, Phase::Final);
        sim_skim_ok.tap(Action::Affix);
        assert!(sim_skim_ok.in_air());
        let r_skim = run_until_water(&mut sim_skim_ok);
        assert_eq!(sim_skim_ok.phase, Phase::Done);
        assert!(r_skim.points > 0);

        // (b2) Clock expires while Skimming -> Edge-Catch Wipeout -> pot lost, immediately Done.
        sim_skim_wipe.combo_pts = 800.0;
        sim_skim_wipe.combo_mult = 2.0;
        let score_wipe_before = sim_skim_wipe.score;
        for _ in 0..(2.0 / DT) as usize {
            sim_skim_wipe.step(DT);
            if sim_skim_wipe.phase == Phase::Done {
                break;
            }
        }
        assert_eq!(sim_skim_wipe.phase, Phase::Done);
        assert_eq!(sim_skim_wipe.score, score_wipe_before);
        let wipe_ev = sim_skim_wipe.drain_events();
        assert!(wipe_ev.iter().any(|e| matches!(
            e,
            SurfEvent::SkimWipeout { lost_points, .. } if *lost_points > 0
        )));

        // (c) Clock expires while Airborne -> splashes mid-flip -> Flop (lost_points > 0, not banked, Done).
        let mut sim_flop = started();
        run_until_air(&mut sim_flop);
        sim_flop.combo_pts = 600.0;
        sim_flop.combo_mult = 2.0;
        sim_flop.time_left = 0.05;
        for _ in 0..15 {
            sim_flop.step(DT);
        }
        assert_eq!(sim_flop.phase, Phase::Final);
        let score_flop_before = sim_flop.score;
        // Start a flip right before water contact so we hit mid-flip.
        while sim_flop.time_to_splash() > 0.25 {
            sim_flop.step(DT);
        }
        sim_flop.tap(Action::Trick);
        let r_flop = run_until_water(&mut sim_flop);
        assert_eq!(sim_flop.phase, Phase::Done);
        assert_eq!(r_flop.entry, Entry::Flop);
        assert!(r_flop.lost_points > 0);
        assert_eq!(r_flop.points, 0);
        assert_eq!(sim_flop.score, score_flop_before);

        // (d) Clock expires while affix_window is open -> entering Final clears affix_window cleanly
        // without emitting a surprise AffixWhiff or wobble.
        let mut sim_final_affix = started();
        sim_final_affix.motion = MotionState::Air;
        sim_final_affix.pos = Vec2::new(0.0, 40.0);
        sim_final_affix.vel = Vec2::new(15.0, 10.0);
        sim_final_affix.heading = sim_final_affix.vel.y.atan2(sim_final_affix.vel.x);
        sim_final_affix.rails.clear();
        sim_final_affix.time_left = 0.02;
        assert_eq!(sim_final_affix.tap(Action::Affix), TapOutcome::Accepted);
        assert!(sim_final_affix.affix_window > 0.0);
        sim_final_affix.drain_events();
        for _ in 0..(0.30 / DT) as usize {
            sim_final_affix.step(DT);
        }
        assert_eq!(sim_final_affix.phase, Phase::Final);
        assert_eq!(sim_final_affix.affix_window, 0.0);
        assert_eq!(sim_final_affix.affix_lockout, 0.0);
        assert!(
            !sim_final_affix
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::AffixWhiff { .. })),
            "entering Phase::Final must clear affix_window without emitting AffixWhiff"
        );
    }

    #[test]
    fn rail_clank_and_rail_pop_grace() {
        // 1. Mid-flip tap in rail capture range emits SurfEvent::RailClank and locks out.
        let mut sim = started();
        run_until_air(&mut sim);
        // Advance until close to the guaranteed Jump 1 rail, then initiate a flip so we're mid-flip on arrival.
        while sim.pos.x < 11.5 {
            sim.step(DT);
        }
        sim.tap(Action::Trick);
        while sim.rail_in_capture_range().is_none() || !sim.is_mid_flip_blocked() {
            sim.step(DT);
            assert!(sim.in_air(), "failed to reach rail mid-flip");
        }
        sim.drain_events();
        assert_eq!(sim.tap(Action::Affix), TapOutcome::Blocked);
        assert!(sim.in_air(), "mid-flip tap must clank, not snap");
        assert!(sim.affix_lockout > 0.0);
        assert!(
            sim.drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::RailClank { .. })),
            "expected SurfEvent::RailClank"
        );

        // 2. Tapping Trick within RAIL_POP_GRACE (0.14 s) after snapping does not eject early.
        let mut sim2 = started();
        run_until_air(&mut sim2);
        while sim2.can_snap_rail_now().is_none() {
            sim2.step(DT);
        }
        assert_eq!(sim2.tap(Action::Affix), TapOutcome::Accepted);
        assert!(sim2.on_rail());
        // Step 0.06 s (< 0.14 s grace) and tap Trick.
        for _ in 0..7 {
            sim2.step(DT);
        }
        assert!(sim2.rail_time < RAIL_POP_GRACE);
        assert_eq!(sim2.tap(Action::Trick), TapOutcome::Ignored);
        assert!(sim2.on_rail(), "must stay on rail during RAIL_POP_GRACE");
        assert_eq!(sim2.rail_pops, 0);

        // Advance past RAIL_POP_GRACE and tap Trick -> RailPopFlip succeeds.
        while sim2.rail_time < RAIL_POP_GRACE + 0.02 {
            sim2.step(DT);
        }
        assert_eq!(sim2.tap(Action::Trick), TapOutcome::Accepted);
        assert!(sim2.in_air());
        assert!(sim2.flipping);
        assert_eq!(sim2.rail_pops, 1);
    }

    #[test]
    fn water_skim_preserves_kinetic_energy() {
        let mut sim = started();
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(60.0, 9.0);
        sim.vel = Vec2::new(24.0, -38.0);
        sim.heading = sim.vel.y.atan2(sim.vel.x);
        sim.arc_apex = 55.0;
        sim.line_apex = 55.0;
        sim.air_time = 2.0;
        // Clear any nearby rails so Water Skim takes priority cleanly.
        sim.rails.clear();

        let entry_speed = sim.speed();
        assert!(entry_speed >= 40.0);
        // Verify time-gated skim capture works even above skim_capture_height() on fast descents!
        assert!(
            sim.pos.y > sim.skim_capture_height(),
            "height {} should exceed raw height gate {}",
            sim.pos.y,
            sim.skim_capture_height()
        );
        assert!(
            sim.can_snap_skim_now(),
            "time-to-splash {:.3}s should permit Water Skim capture",
            sim.time_to_splash()
        );

        assert_eq!(sim.tap(Action::Affix), TapOutcome::Accepted);
        assert!(sim.is_skimming());
        let skim_entry_speed = sim.speed();
        assert!(
            skim_entry_speed >= entry_speed * 0.85,
            "skim speed {skim_entry_speed:.2} < 85% of entry {entry_speed:.2}"
        );

        let mult_after_snap = sim.combo_mult;
        while !sim.in_skim_crest_zone() {
            sim.step(DT);
        }
        assert_eq!(sim.tap(Action::Affix), TapOutcome::Accepted);
        assert!(sim.in_air());
        assert!(
            sim.speed() > entry_speed,
            "Crest Launch exit speed {:.2} must exceed entry speed {:.2}",
            sim.speed(),
            entry_speed
        );
        assert!(
            sim.combo_mult >= (mult_after_snap + 0.99).min(MAX_COMBO_MULT),
            "Crest Launch must grant +1.0x mult"
        );
        // line_apex preserved across skim while arc_apex reset to 0.12!
        assert!(sim.line_apex >= 55.0);
        assert!(sim.arc_apex < 1.0);
    }

    #[test]
    fn delayed_rail_clank_does_not_emit_phantom_whiff() {
        let mut sim = started();
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(40.0, 20.0);
        sim.vel = Vec2::new(20.0, 2.0);
        sim.heading = sim.vel.y.atan2(sim.vel.x);
        sim.wobble = 0.0;
        sim.rails.clear();
        // Place a rail just ahead of capture range (`x0 - 1.5 = 41.5`, yeti starts at `40.0`).
        // At vx = 20 m/s, yeti enters capture range ~0.075 s into the flip (< AFFIX_WINDOW = 0.20 s).
        sim.rails.push(StarRail {
            id: 9001,
            x0: 43.0,
            x1: 63.0,
            y0: 20.0,
            y1: 26.0,
            bow: -2.0,
            tier: 1,
            ridden: false,
        });

        // Start a flip and advance ~0.05 s so the yeti is mid-flip blocked, still short of rail range.
        assert_eq!(sim.tap(Action::Trick), TapOutcome::Accepted);
        for _ in 0..6 {
            sim.step(DT);
        }
        assert!(sim.is_mid_flip_blocked(), "expected mid-flip blocked before tap");
        assert!(
            sim.rail_in_capture_range().is_none(),
            "yeti must be just outside rail capture range on tap"
        );

        // Tap Affix just before entering rail range -> opens affix_window (Accepted, no clank yet).
        sim.drain_events();
        assert_eq!(sim.tap(Action::Affix), TapOutcome::Accepted);
        assert!(sim.affix_window > 0.0);

        // Step forward past AFFIX_WINDOW until rail enters capture range and settles.
        let mut clank_count = 0usize;
        let mut whiff_count = 0usize;
        let mut wobble_on_clank = None;
        for _ in 0..(0.30 / DT) as usize {
            sim.step(DT);
            for ev in sim.drain_events() {
                match ev {
                    SurfEvent::RailClank { .. } => {
                        clank_count += 1;
                        wobble_on_clank = Some(sim.wobble);
                    }
                    SurfEvent::AffixWhiff { .. } => whiff_count += 1,
                    _ => {}
                }
            }
        }

        assert_eq!(clank_count, 1, "expected exactly one delayed RailClank");
        assert_eq!(
            whiff_count, 0,
            "delayed mid-flip RailClank must NOT emit a phantom AffixWhiff"
        );
        let wob = wobble_on_clank.expect("wobble captured on clank");
        assert!(
            wob > 0.20 && wob < 0.40,
            "wobble should only be applied once (~0.30), got {wob:.3}"
        );
        assert!(sim.affix_lockout > 0.0);
        assert_eq!(sim.affix_window, 0.0);
    }

    #[test]
    fn rapid_affix_debounce_cannot_hold_window_open() {
        let mut sim = started();
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(0.0, 50.0);
        sim.vel = Vec2::new(15.0, 14.0);
        sim.heading = sim.vel.y.atan2(sim.vel.x);
        sim.rails.clear();

        // Branch 1: Tapping again at 0.03 s (inside <=0.04 s debounce) returns Ignored and does NOT
        // reset affix_window; the window still expires on schedule at AFFIX_WINDOW (0.20 s).
        let mut sim_expiry = sim.clone();
        assert_eq!(sim_expiry.tap(Action::Affix), TapOutcome::Accepted);
        for _ in 0..3 {
            sim_expiry.step(0.01);
        }
        let win_before_bounce = sim_expiry.affix_window;
        assert_eq!(sim_expiry.tap(Action::Affix), TapOutcome::Ignored);
        assert!(
            (sim_expiry.affix_window - win_before_bounce).abs() < 1e-6,
            "debounce must not reset affix_window ({:.3} -> {:.3})",
            win_before_bounce,
            sim_expiry.affix_window
        );
        sim_expiry.drain_events();
        // Step another 0.18 s (0.21 s total > 0.20 s AFFIX_WINDOW, < 0.23 s if reset had occurred).
        for _ in 0..18 {
            sim_expiry.step(0.01);
        }
        assert_eq!(sim_expiry.affix_window, 0.0, "affix_window must expire on schedule");
        assert!(sim_expiry.affix_lockout > 0.0);
        assert!(
            sim_expiry
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::AffixWhiff { .. })),
            "expected scheduled AffixWhiff at ~0.20 s"
        );

        // Branch 2: Tapping Affix every 0.03 s in open air -> 0.03 s tap is Ignored, 0.06 s+ taps
        // trigger AffixLockout instead of holding affix_window open indefinitely.
        assert_eq!(sim.tap(Action::Affix), TapOutcome::Accepted);
        for _ in 0..3 {
            sim.step(0.01);
        }
        assert_eq!(sim.tap(Action::Affix), TapOutcome::Ignored);
        assert!(sim.affix_window < AFFIX_WINDOW - 0.02);

        let mut lockouts = 0usize;
        for _ in 0..10 {
            for _ in 0..3 {
                sim.step(0.01);
            }
            sim.drain_events();
            assert_eq!(sim.tap(Action::Affix), TapOutcome::Blocked);
            assert_eq!(sim.affix_window, 0.0);
            assert!(sim.affix_lockout > 0.0);
            if sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::AffixLockout { .. }))
            {
                lockouts += 1;
            }
        }
        assert_eq!(lockouts, 10, "every subsequent rapid tap must trigger AffixLockout");
    }
}
