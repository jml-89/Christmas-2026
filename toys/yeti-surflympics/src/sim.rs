//! Yeti Surflympics: a two-minute freestyle heat on a polar sea with automatic underwater
//! hydrofoil carving, procedural Star Rails, Water Skimming, and push-your-luck combo banking.
//!
//! The shipped game is one button that is *held* ([`SurfSim::press`] / [`SurfSim::release`]):
//! pressing it in the air reaches for a Star Rail (or a wave, for a **Water Skim**), and the
//! yeti grinds whatever it grabs for as long as the button stays down; letting go flies off
//! wherever the rail points. Let go on the golden lip for a **Super Lip**, on its white-hot
//! tip for a **Mega Lip**, on a wave's crest for a **Crest Launch**. Hold on too long and
//! the rail runs out (a derail) or the wave closes out (a wipeout). A press that finds nothing
//! within [`REACH_WINDOW`] is a whiff, and mashing is locked out.
//!
//! Star Rails come in very different shapes ([`RailKind`]): short near-vertical kickers, long
//! flat runways, loop-the-loops, humps, swoops, dive bombs that aim back at the sea, and
//! freeform doodles that wander, dip, loop either way up and spiral wherever they like.
//!
//! The sky is stacked in eleven bands of rails, and the six above Santa's flight path each
//! change the rules ([`Zone`]): the **Jet Stream** is a tailwind, **Low Orbit** has thin
//! gravity and giant loops, the **Comet Belt**'s rails are drifting comets that sling their
//! own speed onto every launch, every rail in the **Solar Storm** is a Thunder Rail, grinding
//! in the **Milky Way** pours on multiplier, and up by the **North Star** the heat clock
//! slows to a crawl. Thin air carries far more speed than the thick air by the sea, so
//! momentum is something to climb for.
//!
//! [`SurfSim::trick_tap`] (two-beat **Spin & Stick**, **Breach Spin**, mid-rail **Star Pop**,
//! **Wave/Crest Spin**) is still simulated and tested here, but it is switched off in the
//! front end and no bot uses it.

use std::f32::consts::{PI, TAU};

use engine::sim::Rng;
use glam::Vec2;

pub const GRAVITY: f32 = 14.0;
/// Base paddling/hydrofoil cruise speed under water, m/s.
pub const CRUISE: f32 = 15.0;
/// Maximum attainable speed, m/s.
pub const MAX_SPEED: f32 = 160.0;
/// Soft aerodynamic drag kicks in above this speed at sea level, m/s...
pub const SOFT_DRAG_SPEED: f32 = 76.0;
/// ...and that threshold rises this much for every metre of altitude (see [`soft_drag_speed`]).
pub const SOFT_DRAG_PER_METRE: f32 = 0.11;

const WATER_THRUST: f32 = 22.0;
const WATER_DRAG_BASE: f32 = 0.14;
const WATER_DRAG_PER_SPEED: f32 = 0.36;

/// Automatic breach angle after a clean dive (~60°).
pub const EXIT_ANGLE_CLEAN: f32 = 1.04;
/// Automatic breach angle after a sloppy/flop dive (~53°).
pub const EXIT_ANGLE_SLOPPY: f32 = 0.92;

/// Seconds one 360° revolution takes during Spin & Stick.
pub const FLIP_TIME: f32 = 0.72;
pub const AIR_SPIN: f32 = TAU / FLIP_TIME;
/// Maximum rotations in a single Spin & Stick maneuver (1 = 360°, 2 = 720°, 3 = 1080°).
pub const MAX_TRICK_SPINS: u32 = 3;
/// Gold Stick window opens this fraction of a revolution before each full turn (0.76, 1.76, 2.76).
pub const STICK_EARLY_TOL: f32 = 0.24;
/// Gold Stick window closes this fraction of a revolution after each full turn (1.22, 2.22, 3.22).
pub const STICK_LATE_TOL: f32 = 0.22;
/// Perfect Stick core around each upright full turn (±0.10 turns ≈ 144 ms).
pub const STICK_PERFECT_TOL: f32 = 0.10;
/// Brief stomp-pose poise cooldown after sticking a trick cleanly.
pub const TRICK_POISE_TIME: f32 = 0.28;
/// Lockout penalty after an off-gold trick fumble or early underwater breach whiff.
pub const TRICK_LOCKOUT_FUMBLE: f32 = 0.55;
/// Lockout penalty after over-spinning past 1080° without sticking.
pub const TRICK_LOCKOUT_OVERSPIN: f32 = 0.70;
/// Extra lockout added when mashing trick during lockout.
pub const TRICK_LOCKOUT_SPAM_ADD: f32 = 0.30;
pub const TRICK_LOCKOUT_MAX: f32 = 0.90;
/// Post-splash underwater grace before early Left taps trigger a breach whiff.
pub const WATER_TRICK_GRACE: f32 = 0.18;

/// How fast the board settles its nose onto the flight path when not spinning.
pub const SETTLE: f32 = 7.5;
pub const HEAT_SECONDS: f32 = 120.0;

/// Nose within this of the flight path at splashdown: clean entry.
pub const CLEAN_ERR: f32 = 0.38;
/// Beyond this: belly flop.
pub const FLOP_ERR: f32 = 0.95;
/// Hops shorter than this are not judged.
pub const MIN_JUDGED_AIR: f32 = 0.35;

/// How long a press in the air keeps reaching for something to grab before it whiffs.
pub const REACH_WINDOW: f32 = 0.30;
/// A grab made within this long of pressing the button is a Star Lock.
pub const STAR_LOCK_WINDOW: f32 = 0.09;
/// Lockout penalty after a whiffed press or rail clank.
pub const AFFIX_LOCKOUT_WHIFF: f32 = 0.55;
/// Extra lockout added when pressing during lockout.
pub const AFFIX_LOCKOUT_SPAM_ADD: f32 = 0.30;
pub const AFFIX_LOCKOUT_MAX: f32 = 0.90;
/// Lockout after bailing: letting go of a rail ridden for less than [`RAIL_BAIL_TIME`], short
/// of its lip.
pub const AFFIX_LOCKOUT_EARLY_DROP: f32 = 0.35;
pub const RAIL_BAIL_TIME: f32 = 0.45;

/// Minimum time on a rail before letting go takes effect (a release before then waits for it).
pub const RAIL_GRACE: f32 = 0.22;
/// Minimum time on a rail before Left input can Rail Pop (prevents frame-1 accidental pops).
pub const RAIL_POP_GRACE: f32 = 0.14;
/// Mid-rail Star Crystal sweet spot (`u` centered around 0.50) for high-vertical Star Pop.
pub const RAIL_STAR_POP_MIN_U: f32 = 0.38;
pub const RAIL_STAR_POP_MAX_U: f32 = 0.62;
/// Letting go before the golden lip flings the yeti wherever the rail points: up, along or
/// straight down at the sea. Where it points at least this far upward (sine of its angle) the
/// fling carries a little boost and a few points.
pub const RAIL_FLING_MIN_RISE: f32 = 0.2;
/// The last few metres of a rail cannot be caught: there is no time left to ride them.
pub const RAIL_CATCH_END_MARGIN: f32 = 3.0;
/// No rail dips closer to the sea than this.
pub const RAIL_MIN_ALTITUDE: f32 = 3.0;
/// Points and multiplier for riding all the way round a loop-the-loop.
pub const RAIL_LOOP_POINTS: u32 = 250;
pub const RAIL_LOOP_MULT: f32 = 0.35;
/// How much of gravity a rail lets through: dives pick up speed, climbs shed a little.
pub const RAIL_GRAVITY_SHARE: f32 = 0.35;

/// Minimum time skimming before an input can pop off the wave.
pub const SKIM_GRACE: f32 = 0.16;
/// Crest Sweet Spot window during a water skim.
pub const SKIM_CREST_START: f32 = 0.45;
pub const SKIM_CREST_END: f32 = 0.95;
/// Time-to-splash gate (seconds) for forgiving high-speed Water Skim capture.
pub const SKIM_TIME_WINDOW: f32 = 0.28;

/// Altitude bands of Star Rails, sea to space.
pub const BANDS: usize = 11;
/// The six bands above Santa's flight path, each with its own trick (see [`Zone`]).
pub const BAND_JET: usize = 5;
pub const BAND_ORBIT: usize = 6;
pub const BAND_COMET: usize = 7;
pub const BAND_STORM: usize = 8;
pub const BAND_MILKY: usize = 9;
pub const BAND_STAR: usize = 10;
/// Per altitude band: how much bigger rails get, where they start, and the gap between them.
const BAND_SCALE: [f32; BANDS] = [1.0, 1.4, 1.9, 2.3, 2.8, 3.3, 3.6, 4.0, 4.1, 4.3, 4.4];
const BAND_ALTITUDE: [(f32, f32); BANDS] = [
    (5.5, 9.2),
    (18.0, 33.0),
    (48.0, 74.0),
    (95.0, 130.0),
    (155.0, 188.0),
    (225.0, 262.0),
    (335.0, 385.0),
    (462.0, 515.0),
    (625.0, 680.0),
    (765.0, 820.0),
    (900.0, 945.0),
];
const BAND_SPACING: [(f32, f32); BANDS] = [
    (30.0, 42.0),
    (52.0, 72.0),
    (75.0, 100.0),
    (100.0, 135.0),
    (120.0, 160.0),
    (110.0, 160.0),
    (130.0, 180.0),
    (120.0, 170.0),
    (120.0, 170.0),
    (110.0, 150.0),
    (110.0, 150.0),
];

/// The Jet Stream: a screaming tailwind between these altitudes. It shoves an airborne yeti
/// forward at `JET_TAILWIND` m/s² (up to `JET_SPEED`), rails inside it grind `JET_RAIL_ACCEL`
/// m/s² harder, and nothing in it feels the soft speed drag.
pub const JET_STREAM: (f32, f32) = (205.0, 300.0);
pub const JET_TAILWIND: f32 = 16.0;
pub const JET_SPEED: f32 = 135.0;
pub const JET_RAIL_ACCEL: f32 = 12.0;
/// Low Orbit: from here up to the Comet Belt gravity drops to `LOW_ORBIT_GRAVITY` of normal
/// and arcs go long and floaty. Loops ridden up here whip twice as hard and pay double.
pub const LOW_ORBIT_FLOOR: f32 = 310.0;
pub const LOW_ORBIT_GRAVITY: f32 = 0.5;
/// The Comet Belt: every rail above this is a comet drifting along at `COMET_DRIFT` m/s. Its
/// own speed is slung on top of whatever launch the yeti makes off it, and it pays
/// `COMET_GRIND_MULT` times the grind points.
pub const COMET_BELT_FLOOR: f32 = 440.0;
pub const COMET_DRIFT: (f32, f32) = (14.0, 24.0);
pub const COMET_GRIND_MULT: f32 = 2.5;
/// The Solar Storm: every rail from here up to the Milky Way is a crackling Thunder Rail.
pub const SOLAR_STORM_FLOOR: f32 = 600.0;
/// The Milky Way: grinding a rail here adds `MILKY_MULT_PER_SECOND` to the multiplier for
/// every second the yeti hangs on.
pub const MILKY_WAY_FLOOR: f32 = 740.0;
pub const MILKY_MULT_PER_SECOND: f32 = 0.6;
/// The North Star: above this time crawls. The heat clock and Krampus's fuse both run at
/// `NORTH_STAR_CLOCK` of their usual pace.
pub const NORTH_STAR_FLOOR: f32 = 880.0;
pub const NORTH_STAR_CLOCK: f32 = 0.3;
/// The top of the sky: above this the yeti is hauled back down.
pub const SKY_CEILING: f32 = 1010.0;
/// From the Comet Belt up the sky is thick with stardust and nothing climbs through it faster
/// than this, m/s: about one stratum per launch. The rest of a launch goes forward instead.
pub const HIGH_SKY_CLIMB: f32 = 66.0;
/// ...and by the North Star, slower still: there is nowhere higher to go.
pub const TOP_MAX_CLIMB: f32 = 40.0;

/// Speed every completed loop-the-loop whips on, m/s (double in Low Orbit).
pub const LOOP_WHIP: f32 = 3.5;
/// At speed the white-hot tip stretches back so it always lasts at least this long, seconds.
pub const TIP_MIN_SECONDS: f32 = 0.15;

/// The gimmick the air has at an altitude.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// Sea level to Santa's flight path: plain polar night.
    Sky,
    JetStream,
    LowOrbit,
    CometBelt,
    SolarStorm,
    MilkyWay,
    NorthStar,
}

impl Zone {
    /// Every zone with a rule of its own, lowest first.
    pub const SPECIAL: [Zone; 6] = [
        Zone::JetStream,
        Zone::LowOrbit,
        Zone::CometBelt,
        Zone::SolarStorm,
        Zone::MilkyWay,
        Zone::NorthStar,
    ];

    pub fn at(y: f32) -> Zone {
        if y >= NORTH_STAR_FLOOR {
            Zone::NorthStar
        } else if y >= MILKY_WAY_FLOOR {
            Zone::MilkyWay
        } else if y >= SOLAR_STORM_FLOOR {
            Zone::SolarStorm
        } else if y >= COMET_BELT_FLOOR {
            Zone::CometBelt
        } else if y >= LOW_ORBIT_FLOOR {
            Zone::LowOrbit
        } else if y >= JET_STREAM.0 && y < JET_STREAM.1 {
            Zone::JetStream
        } else {
            Zone::Sky
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Zone::Sky => "POLAR SKY",
            Zone::JetStream => "JET STREAM",
            Zone::LowOrbit => "LOW ORBIT",
            Zone::CometBelt => "COMET BELT",
            Zone::SolarStorm => "SOLAR STORM",
            Zone::MilkyWay => "MILKY WAY",
            Zone::NorthStar => "NORTH STAR",
        }
    }

    /// Index into [`LANDMARKS`] of the bonus for first reaching this zone.
    pub fn landmark(self) -> Option<usize> {
        Zone::SPECIAL.iter().position(|&z| z == self).map(|i| i + 4)
    }
}

/// The fastest the yeti can climb at altitude `y`, m/s (see [`HIGH_SKY_CLIMB`]).
pub fn climb_limit(y: f32) -> f32 {
    if y >= NORTH_STAR_FLOOR {
        TOP_MAX_CLIMB
    } else if y >= COMET_BELT_FLOOR {
        HIGH_SKY_CLIMB
    } else {
        f32::INFINITY
    }
}

/// How quickly a climb faster than [`climb_limit`] is turned into forward speed, per second.
const CLIMB_BLEED: f32 = 6.0;

/// Gravity at altitude `y`, m/s²: thin through Low Orbit, full above and below it, and
/// hauling hard on anything that overshoots the top of the sky.
pub fn gravity_at(y: f32) -> f32 {
    if (LOW_ORBIT_FLOOR..COMET_BELT_FLOOR).contains(&y) {
        GRAVITY * LOW_ORBIT_GRAVITY
    } else {
        GRAVITY + ((y - SKY_CEILING) * 1.6).clamp(0.0, 60.0)
    }
}

/// The speed above which the air starts to drag at altitude `y`, m/s: thick down by the sea,
/// thin enough up high to carry far more momentum.
pub fn soft_drag_speed(y: f32) -> f32 {
    (SOFT_DRAG_SPEED + SOFT_DRAG_PER_METRE * y.max(0.0)).min(MAX_SPEED - 15.0)
}

/// Seconds a free fall from altitude `y` with vertical speed `vy` takes to reach the sea,
/// through whatever gravity each altitude has on the way.
pub fn fall_time(y: f32, vy: f32) -> f32 {
    const STEP: f32 = 0.02;
    let (mut y, mut vy, mut t) = (y.max(0.0), vy, 0.0);
    while t < 60.0 {
        if y < LOW_ORBIT_FLOOR && (vy <= 0.0 || y + vy * vy / (2.0 * GRAVITY) < LOW_ORBIT_FLOOR) {
            // Full gravity all the way down from here.
            return t + (vy + (vy * vy + 2.0 * GRAVITY * y).sqrt()) / GRAVITY;
        }
        let cap = climb_limit(y);
        if vy > cap {
            vy = cap + (vy - cap) * (-CLIMB_BLEED * STEP).exp();
        }
        let v1 = vy - gravity_at(y) * STEP;
        y += 0.5 * (vy + v1) * STEP;
        vy = v1;
        t += STEP;
    }
    t
}

/// Maximum unbanked combo multiplier.
pub const MAX_COMBO_MULT: f32 = 16.0;

/// Krampus comes hunting once the unbanked multiplier reaches this.
pub const KRAMPUS_WAKE_MULT: f32 = 5.0;
/// Seconds from the moment he wakes until he catches the yeti, if nothing holds him up.
pub const KRAMPUS_FUSE: f32 = 12.0;
/// He never wakes with less than this to spare over the fall to the sea: a yeti that wakes him
/// at the top of a huge launch, or on a rail about to throw it there, still gets a fair run
/// at the water.
pub const KRAMPUS_HEAD_START: f32 = 6.0;
/// Seconds a Mega Lip or a Thunderclap throws him back at the start of a chase...
pub const KRAMPUS_MEGA_KICK: f32 = 1.4;
pub const KRAMPUS_THUNDER_KICK: f32 = 3.0;
/// ...and the chase time after which those kicks are worth half as much.
pub const KRAMPUS_KICK_HALF_LIFE: f32 = 10.0;
/// Seconds a derail costs.
pub const KRAMPUS_DERAIL_COST: f32 = 1.0;
/// How far behind he is drawn for every second he is away, metres.
pub const KRAMPUS_METRES_PER_SECOND: f32 = 4.0;
/// Diving in with Krampus this close (seconds) pays a Close Shave bonus, up to
/// `CLOSE_SHAVE_BONUS` extra at the last instant.
pub const CLOSE_SHAVE_WINDOW: f32 = 2.5;
pub const CLOSE_SHAVE_BONUS: f32 = 0.5;
/// Seconds the yeti cannot grab anything after Krampus rips the pot away.
pub const SNATCH_LOCKOUT: f32 = 1.0;

/// Launching from the white-hot tip of a lip: points, multiplier and boost.
pub const MEGA_LIP_POINTS: u32 = 650;
pub const MEGA_LIP_MULT: f32 = 1.0;
pub const MEGA_LIP_BOOST: f32 = 11.0;
/// Boost off the golden lip short of the tip, and extra boost a Thunderclap adds.
pub const SUPER_LIP_BOOST: f32 = 5.5;
/// Every lip launch is this much bigger for each altitude band the rail is up.
pub const LIP_BOOST_PER_TIER: f32 = 1.6;
pub const THUNDERCLAP_BOOST: f32 = 10.0;
/// Riding off the end of a rail without launching derails the yeti: multiplier lost, share of
/// speed kept, and seconds before it can grab anything again.
pub const DERAIL_MULT_LOSS: f32 = 1.0;
pub const DERAIL_SPEED_KEEP: f32 = 0.8;
pub const DERAIL_LOCKOUT: f32 = 0.45;
/// A rail ridden for less than this cannot derail: there was no time to launch.
pub const DERAIL_MIN_RIDE: f32 = 0.6;
/// Per altitude band: the chance a rail is a crackling Thunder Rail (Mega Lip doubles the pot,
/// a derail halves it).
pub const THUNDER_CHANCE: [f32; BANDS] = [0.0, 0.10, 0.14, 0.18, 0.22, 0.16, 0.20, 0.24, 1.0, 0.22, 0.26];

/// Sky landmarks: altitude in metres, name, one-off bonus.
pub const LANDMARKS: [(f32, &str, u32); 10] = [
    (22.0, "Cloud deck", 500),
    (55.0, "Northern lights", 1500),
    (110.0, "The Moon", 4000),
    (175.0, "Santa's flight path", 10000),
    (JET_STREAM.0 + 15.0, "The jet stream", 20000),
    (LOW_ORBIT_FLOOR + 15.0, "Low orbit", 35000),
    (COMET_BELT_FLOOR + 15.0, "The comet belt", 60000),
    (SOLAR_STORM_FLOOR + 15.0, "The solar storm", 70000),
    (MILKY_WAY_FLOOR + 15.0, "The Milky Way", 85000),
    (NORTH_STAR_FLOOR + 15.0, "The North Star", 100000),
];

/// Heat score needed for each medal: Bronze, Silver, Gold, Platinum.
pub const MEDAL_SCORES: [u32; 4] = [20_000, 150_000, 450_000, 900_000];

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

/// Immediate feedback from [`SurfSim::press`], [`SurfSim::release`] and
/// [`SurfSim::trick_tap`], so audio/UI stay silent on inputs that did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapOutcome {
    /// Nothing happened yet (e.g. pressed under water, let go in mid-air, grace window).
    Ignored,
    /// The input did something: grabbed, kept hold, launched.
    Accepted,
    /// The input hit a lockout, trick fumble, early breach whiff, or mid-flip rail clank.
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

/// The shape family of a Star Rail; decides its length, loops, and exit angle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailKind {
    /// Classic upward scoop with a mid-angle lip.
    Scoop,
    /// Short and steep: fires the yeti almost straight up.
    Kicker,
    /// Very long, nearly flat speed strip with a shallow lip.
    Runway,
    /// A full vertical loop-the-loop before the lip.
    Loop,
    /// Two loops back to back.
    DoubleLoop,
    /// Roller-coaster humps.
    Wave,
    /// Plunges downhill, then swoops back up into a steep lip.
    Swoop,
    /// Plunges downhill and spits the yeti at the sea (a Water Skim setup).
    DiveBomb,
    /// Three shrinking loops in a row.
    Corkscrew,
    /// A doodle: wanders up and down, loops over or under, curls into spirals, and ends
    /// wherever it likes. No two are alike.
    Freeform,
}

impl RailKind {
    pub const ALL: [RailKind; 10] = [
        RailKind::Scoop,
        RailKind::Kicker,
        RailKind::Runway,
        RailKind::Loop,
        RailKind::DoubleLoop,
        RailKind::Wave,
        RailKind::Swoop,
        RailKind::DiveBomb,
        RailKind::Corkscrew,
        RailKind::Freeform,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RailKind::Scoop => "STAR RAIL",
            RailKind::Kicker => "KICKER",
            RailKind::Runway => "STAR RUNWAY",
            RailKind::Loop => "LOOP RAIL",
            RailKind::DoubleLoop => "DOUBLE LOOP",
            RailKind::Wave => "WAVE RAIL",
            RailKind::Swoop => "SWOOP RAIL",
            RailKind::DiveBomb => "DIVE BOMB",
            RailKind::Corkscrew => "CORKSCREW",
            RailKind::Freeform => "WILD RAIL",
        }
    }
}

/// A glowing Star Rail suspended in the polar sky: an arbitrary curve (it may loop back over
/// itself) stored as a polyline and ridden by arc length `s`.
#[derive(Clone, Debug)]
pub struct StarRail {
    pub id: u32,
    /// Altitude tier 0..=10 (Sea-Spray .. the North Star).
    pub tier: u8,
    pub ridden: bool,
    pub kind: RailKind,
    /// A crackling Thunder Rail: a Mega Lip off it doubles the pot, a derail halves it.
    pub charged: bool,
    /// A comet: the whole rail drifts rightward at this speed, m/s (0 for a fixed rail).
    pub drift: f32,
    pts: Vec<Vec2>,
    /// Arc length from the start to each point of `pts`.
    cum: Vec<f32>,
    lip_s: f32,
    tip_s: f32,
    loop_marks: Vec<f32>,
    loop_centres: Vec<Vec2>,
    /// Bounding box corners.
    pub min: Vec2,
    pub max: Vec2,
}

impl StarRail {
    fn from_points(
        id: u32,
        tier: u8,
        kind: RailKind,
        pts: Vec<Vec2>,
        lip_index: usize,
        loop_marks: Vec<f32>,
        loop_centres: Vec<Vec2>,
    ) -> Self {
        debug_assert!(pts.len() >= 2);
        let mut cum = Vec::with_capacity(pts.len());
        let (mut total, mut min, mut max) = (0.0, pts[0], pts[0]);
        cum.push(0.0);
        for pair in pts.windows(2) {
            total += (pair[1] - pair[0]).length();
            cum.push(total);
            min = min.min(pair[1]);
            max = max.max(pair[1]);
        }
        // The white-hot tip is a fixed stretch at the very end; the gold lip before it is
        // stretched back (never into a loop) so there is always room to see the tip coming.
        let tip_len = (3.0 + 2.0 * tier as f32 + 2.0 * tier.saturating_sub(4) as f32)
            .min(20.0)
            .min(0.2 * total);
        let last_loop = loop_marks.iter().fold(0.0_f32, |m, &l| m.max(l));
        let earliest = (0.35 * total).max(last_loop + 0.5);
        let lip_s = cum[lip_index.min(pts.len() - 2)]
            .min(total - 3.0 * tip_len)
            .max(earliest)
            .min(total - tip_len);
        let tip_s = total - tip_len;
        Self {
            id,
            tier,
            ridden: false,
            kind,
            charged: false,
            drift: 0.0,
            pts,
            cum,
            lip_s,
            tip_s,
            loop_marks,
            loop_centres,
            min,
            max,
        }
    }

    /// The classic scooped parabola from `(x0, y0)` to `(x1, y1)`; a negative `bow` sags the
    /// middle so the far end turns up into a launch lip.
    pub fn scoop(id: u32, tier: u8, x0: f32, y0: f32, x1: f32, y1: f32, bow: f32) -> Self {
        const SEGS: usize = 25;
        let pts = (0..=SEGS)
            .map(|i| {
                let u = i as f32 / SEGS as f32;
                Vec2::new(x0 + (x1 - x0) * u, y0 + (y1 - y0) * u + 4.0 * bow * u * (1.0 - u))
            })
            .collect();
        // Point 17 of 25 is u = 0.68.
        Self::from_points(id, tier, RailKind::Scoop, pts, 17, Vec::new(), Vec::new())
    }

    /// Total ridable length along the curve, metres.
    pub fn len(&self) -> f32 {
        self.cum[self.cum.len() - 1]
    }

    /// The polyline, for drawing.
    pub fn points(&self) -> &[Vec2] {
        &self.pts
    }

    /// Arc length at each of [`Self::points`].
    pub fn point_lengths(&self) -> &[f32] {
        &self.cum
    }

    pub fn start(&self) -> Vec2 {
        self.pts[0]
    }

    pub fn end(&self) -> Vec2 {
        self.pts[self.pts.len() - 1]
    }

    /// Arc length where the golden Super Lip zone begins.
    pub fn lip_s(&self) -> f32 {
        self.lip_s
    }

    /// Arc length where the white-hot Mega Lip tip begins.
    pub fn tip_s(&self) -> f32 {
        self.tip_s
    }

    /// Where the white-hot tip begins for a yeti grinding at `speed`: the faster the grind,
    /// the further back it reaches, so the tip never flashes by in less than
    /// [`TIP_MIN_SECONDS`] (but it never swallows more than the golden lip).
    pub fn tip_s_at(&self, speed: f32) -> f32 {
        self.tip_s.min(self.len() - speed * TIP_MIN_SECONDS).max(self.lip_s)
    }

    /// Slide the whole rail `dx` metres along the sky (comets drift).
    fn shift(&mut self, dx: f32) {
        for p in self.pts.iter_mut().chain(self.loop_centres.iter_mut()) {
            p.x += dx;
        }
        self.min.x += dx;
        self.max.x += dx;
    }

    /// Arc lengths at which each loop-the-loop is completed.
    pub fn loop_marks(&self) -> &[f32] {
        &self.loop_marks
    }

    /// The centre of each loop-the-loop.
    pub fn loop_centres(&self) -> &[Vec2] {
        &self.loop_centres
    }

    /// Index of the segment containing arc length `s`, and how far along it (0..=1).
    fn locate(&self, s: f32) -> (usize, f32) {
        let s = s.clamp(0.0, self.len());
        let i = self.cum.partition_point(|&c| c <= s).clamp(1, self.pts.len() - 1) - 1;
        let seg = (self.cum[i + 1] - self.cum[i]).max(1e-6);
        (i, ((s - self.cum[i]) / seg).clamp(0.0, 1.0))
    }

    pub fn point_at(&self, s: f32) -> Vec2 {
        let (i, f) = self.locate(s);
        self.pts[i].lerp(self.pts[i + 1], f)
    }

    /// Direction of travel at arc length `s`, radians (a full circle: loops go upside down).
    pub fn angle_at(&self, s: f32) -> f32 {
        let (i, _) = self.locate(s);
        let d = self.pts[i + 1] - self.pts[i];
        d.y.atan2(d.x)
    }

    /// Direction of travel off the end of the lip.
    pub fn end_angle(&self) -> f32 {
        self.angle_at(self.len())
    }

    /// Closest point of the rail to `p`, as `(arc length, distance)`, looking no further along
    /// than `max_s`.
    pub fn nearest(&self, p: Vec2, max_s: f32) -> (f32, f32) {
        let mut best = (0.0, f32::INFINITY);
        for i in 0..self.pts.len() - 1 {
            if self.cum[i] > max_s {
                break;
            }
            let (a, b) = (self.pts[i], self.pts[i + 1]);
            let ab = b - a;
            let f = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let s = (self.cum[i] + f * (self.cum[i + 1] - self.cum[i])).min(max_s);
            let d = self.point_at(s).distance(p);
            if d < best.1 {
                best = (s, d);
            }
        }
        best
    }

    /// Where a yeti at `p` would lock on, if the rail is within `tol`: `(arc length, distance)`.
    /// The last few metres of the lip cannot be caught.
    pub fn capture_at(&self, p: Vec2, tol: f32) -> Option<(f32, f32)> {
        if p.x < self.min.x - tol || p.x > self.max.x + tol || p.y < self.min.y - tol || p.y > self.max.y + tol {
            return None;
        }
        let hit = self.nearest(p, (self.len() - RAIL_CATCH_END_MARGIN).max(0.0));
        (hit.1 <= tol).then_some(hit)
    }
}

/// Lays a rail down piece by piece: straights, constant-curvature bends, and full loops.
struct RailPath {
    pts: Vec<Vec2>,
    heading: f32,
    len: f32,
    lip_index: usize,
    loop_marks: Vec<f32>,
    loop_centres: Vec<Vec2>,
}

impl RailPath {
    fn new(start: Vec2, heading: f32) -> Self {
        Self {
            pts: vec![start],
            heading,
            len: 0.0,
            lip_index: 0,
            loop_marks: Vec::new(),
            loop_centres: Vec::new(),
        }
    }

    fn push(&mut self, heading: f32, dist: f32) {
        let last = self.pts[self.pts.len() - 1];
        self.pts.push(last + Vec2::from_angle(heading) * dist);
        self.len += dist;
    }

    fn line(&mut self, len: f32) -> &mut Self {
        let n = (len / 6.0).ceil().max(1.0) as usize;
        for _ in 0..n {
            self.push(self.heading, len / n as f32);
        }
        self
    }

    /// Bend smoothly from the current heading to `heading` over `len` metres.
    fn bend(&mut self, heading: f32, len: f32) -> &mut Self {
        let turn = heading - self.heading;
        let n = (turn.abs() / 0.14).ceil().max((len / 6.0).ceil()).max(1.0) as usize;
        for i in 0..n {
            let mid = self.heading + turn * (i as f32 + 0.5) / n as f32;
            self.push(mid, len / n as f32);
        }
        self.heading = heading;
        self
    }

    /// One full counter-clockwise loop-the-loop, ending where it began.
    fn loop_the_loop(&mut self, radius: f32) -> &mut Self {
        let heading = self.heading;
        let bottom = self.pts[self.pts.len() - 1];
        self.loop_centres
            .push(bottom + Vec2::from_angle(heading + PI * 0.5) * radius);
        self.bend(heading + TAU, TAU * radius);
        self.heading = heading;
        self.loop_marks.push(self.len);
        self
    }

    /// One full clockwise loop, the other way up: over the edge, round underneath and back up
    /// to where it began.
    fn dip_loop(&mut self, radius: f32) -> &mut Self {
        let heading = self.heading;
        let top = self.pts[self.pts.len() - 1];
        self.loop_centres
            .push(top + Vec2::from_angle(heading - PI * 0.5) * radius);
        self.bend(heading - TAU, TAU * radius);
        self.heading = heading;
        self.loop_marks.push(self.len);
        self
    }

    /// A spiral of `turns` counter-clockwise loops whose radius runs from `r0` to `r1`.
    fn curl(&mut self, turns: u32, r0: f32, r1: f32) -> &mut Self {
        const PER_TURN: usize = 48;
        let (heading, n) = (self.heading, turns as usize * PER_TURN);
        let step = TAU / PER_TURN as f32;
        for i in 0..n {
            let radius = r0 + (r1 - r0) * (i as f32 + 0.5) / n as f32;
            if i % PER_TURN == 0 {
                let here = self.pts[self.pts.len() - 1];
                let facing = heading + step * i as f32;
                self.loop_centres
                    .push(here + Vec2::from_angle(facing + PI * 0.5) * radius);
            }
            self.push(heading + step * (i as f32 + 0.5), radius * step);
            if (i + 1) % PER_TURN == 0 {
                self.loop_marks.push(self.len);
            }
        }
        self
    }

    /// Everything laid after this is the golden Super Lip zone.
    fn lip(&mut self) -> &mut Self {
        self.lip_index = self.pts.len() - 1;
        self
    }

    fn finish(&mut self, id: u32, tier: u8, kind: RailKind) -> StarRail {
        // Keep every rail clear of the sea.
        let lowest = self.pts.iter().fold(f32::INFINITY, |m, p| m.min(p.y));
        let lift = (RAIL_MIN_ALTITUDE - lowest).max(0.0);
        let lifted = |p: &Vec2| Vec2::new(p.x, p.y + lift);
        let pts = self.pts.iter().map(lifted).collect();
        let loop_centres = self.loop_centres.iter().map(lifted).collect();
        StarRail::from_points(
            id,
            tier,
            kind,
            pts,
            self.lip_index,
            std::mem::take(&mut self.loop_marks),
            loop_centres,
        )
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
    /// Krampus was hunting when the yeti dived to safety.
    pub escaped: bool,
    /// Extra share of the bank paid for diving with Krampus close (0 when he was far or absent).
    pub close_shave: f32,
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
    TrickStart {
        pos: Vec2,
        apex: bool,
    },
    TrickStick {
        pos: Vec2,
        spins: u32,
        perfect: bool,
        apex: bool,
        stale: bool,
        points: u32,
    },
    TrickFumble {
        pos: Vec2,
    },
    TrickOverspin {
        pos: Vec2,
    },
    TrickWhiff {
        pos: Vec2,
    },
    TrickLockout {
        pos: Vec2,
    },
    RailSnap {
        pos: Vec2,
        tier: u8,
        kind: RailKind,
        tight: bool,
        charged: bool,
        points: u32,
    },
    RailPopFlip {
        pos: Vec2,
        star_pop: bool,
        points: u32,
    },
    RailLaunch {
        pos: Vec2,
        super_lip: bool,
        /// Launched from the white-hot tip.
        mega: bool,
        speed: f32,
        points: u32,
    },
    RailDrop {
        pos: Vec2,
    },
    /// Rode off the end of a rail without launching. `zapped` is the pot a Thunder Rail burned.
    RailDerail {
        pos: Vec2,
        zapped: u32,
    },
    /// A Mega Lip off a Thunder Rail doubled the pot (`bonus` is the pot value it added).
    Thunderclap {
        pos: Vec2,
        bonus: u32,
    },
    /// Left a comet, which slung its own `speed` on top of the launch.
    CometSling {
        pos: Vec2,
        speed: f32,
    },
    /// The multiplier got hot enough to wake Krampus.
    KrampusWake,
    /// Krampus caught the yeti in the open and took the whole pot.
    KrampusSnatch {
        pos: Vec2,
        lost_points: u32,
    },
    /// Rode all the way round a loop-the-loop (`count` loops so far on this rail).
    RailLoop {
        pos: Vec2,
        count: u32,
        points: u32,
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

/// Krampus on his rocket sled. He wakes when the unbanked multiplier reaches
/// [`KRAMPUS_WAKE_MULT`] and arrives [`KRAMPUS_FUSE`] seconds later (longer if the yeti was
/// already committed to a huge arc, see [`KRAMPUS_HEAD_START`]) to take the whole pot,
/// unless the yeti is under water by then. Mega Lips hold him up (less and less as the chase
/// drags on), derails help him, and diving in is the only way to lose him. The danger is being
/// too high to get down in time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Krampus {
    pub hunting: bool,
    /// Seconds until he catches the yeti.
    pub fuse: f32,
    /// Seconds this chase has lasted.
    pub chase_time: f32,
    /// Where to draw him.
    pub pos: Vec2,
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

    // Active jump / Spin & Stick / freshness state.
    pub air_time: f32,
    pub water_time: f32,
    /// Peak altitude of the current airborne arc (reset on skim to enforce the >= 3.5 m guard).
    pub arc_apex: f32,
    /// Peak altitude across the entire unbanked line (reported in JumpReport & splash score).
    pub line_apex: f32,
    /// Total stuck 360° revolutions across the current unbanked line (1 per 360°, 2 per 720°, 3 per 1080°).
    pub jump_flips: u32,
    /// Distinct stuck trick maneuvers across the current unbanked line.
    pub jump_tricks: u32,
    pub jump_rails: u32,
    pub jump_skims: u32,
    /// Tricks stuck on the current uninterrupted air arc (resets on water, Star Rail, or Water Skim).
    pub arc_tricks: u32,
    /// True once the Apex Zenith bonus has been claimed on the current air arc.
    pub arc_apex_used: bool,
    pub flipping: bool,
    /// Continuous spin angle during active Spin & Stick (`[0, (MAX_TRICK_SPINS + STICK_LATE_TOL) * TAU]`).
    pub flip_angle: f32,
    /// Elapsed seconds in the current Spin & Stick maneuver (for hardware debounce).
    pub spin_time: f32,
    /// True if the active spin started inside or swept through the Apex Zenith window.
    pub spin_saw_apex: bool,
    /// Brief celebration poise after sticking a trick before starting the next spin.
    pub trick_poise: f32,
    /// Anti-mash / fumble lockout for [`SurfSim::trick_tap`], mirroring `affix_lockout`.
    pub trick_lockout: f32,
    pub breach_flip_queued: bool,
    /// Accumulated craft/precision credit and mistakes on the current line for the Style judge.
    pub line_style: f32,
    pub line_fumbles: u32,

    // The one button, and its anti-spam lockout.
    /// The button is down.
    pub grip: bool,
    /// This press is still reaching: it was made in the air less than [`REACH_WINDOW`] ago
    /// and has not grabbed anything yet.
    pub grip_live: bool,
    /// Seconds the button has been down.
    pub grip_time: f32,
    pub affix_lockout: f32,
    /// Pitch wobble from whiff / fumble / air-brake stumble, decays toward 0.
    pub wobble: f32,

    // Rail & Skim timers.
    pub rail_time: f32,
    pub rail_speed: f32,
    /// Arc length travelled along the current rail, metres.
    pub rail_s: f32,
    /// Loops completed on the current rail.
    pub rail_loops: u32,
    pub skim_time: f32,

    /// The pot thief on the rocket sled.
    pub krampus: Krampus,

    // Procedural Star Rails.
    pub rails: Vec<StarRail>,
    band_cursor: [f32; BANDS],
    next_rail_id: u32,
    rng: Rng,

    // Heat statistics.
    pub jumps: u32,
    pub clean_entries: u32,
    pub flops: u32,
    pub total_flips: u32,
    pub total_tricks: u32,
    pub perfect_sticks: u32,
    pub apex_tricks: u32,
    pub total_rails: u32,
    pub total_skims: u32,
    pub super_lips: u32,
    pub crest_launches: u32,
    pub rail_pops: u32,
    pub star_pops: u32,
    pub total_loops: u32,
    pub mega_lips: u32,
    pub derails: u32,
    pub thunderclaps: u32,
    pub comet_slings: u32,
    pub krampus_escapes: u32,
    pub krampus_snatches: u32,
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
            water_time: 0.0,
            arc_apex: 0.0,
            line_apex: 0.0,
            jump_flips: 0,
            jump_tricks: 0,
            jump_rails: 0,
            jump_skims: 0,
            arc_tricks: 0,
            arc_apex_used: false,
            flipping: false,
            flip_angle: 0.0,
            spin_time: 0.0,
            spin_saw_apex: false,
            trick_poise: 0.0,
            trick_lockout: 0.0,
            breach_flip_queued: false,
            line_style: 0.0,
            line_fumbles: 0,
            grip: false,
            grip_live: false,
            grip_time: 0.0,
            affix_lockout: 0.0,
            wobble: 0.0,
            rail_time: 0.0,
            rail_speed: 0.0,
            rail_s: 0.0,
            rail_loops: 0,
            skim_time: 0.0,
            krampus: Krampus::default(),
            rails: Vec::with_capacity(64),
            band_cursor: [0.0; BANDS],
            next_rail_id: 1,
            rng: Rng::new(seed),
            jumps: 0,
            clean_entries: 0,
            flops: 0,
            total_flips: 0,
            total_tricks: 0,
            perfect_sticks: 0,
            apex_tricks: 0,
            total_rails: 0,
            total_skims: 0,
            super_lips: 0,
            crest_launches: 0,
            rail_pops: 0,
            star_pops: 0,
            total_loops: 0,
            mega_lips: 0,
            derails: 0,
            thunderclaps: 0,
            comet_slings: 0,
            krampus_escapes: 0,
            krampus_snatches: 0,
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
        self.rails.push(StarRail::scoop(id, 0, 14.0, 5.5, 36.0, 11.2, -1.6));
        self.band_cursor = [68.0, 56.0, 95.0, 140.0, 190.0, 230.0, 290.0, 330.0, 370.0, 410.0, 450.0];
        self.stream_rails();
    }

    fn alloc_rail_id(&mut self) -> u32 {
        let id = self.next_rail_id;
        self.next_rail_id = self.next_rail_id.wrapping_add(1).max(1);
        id
    }

    fn roll_rail_kind(&mut self, band: usize) -> RailKind {
        // The Jet Stream is runways to build speed on and kickers up into orbit, Low Orbit is
        // all loops, and comets are long sweeping tails.
        const JET: [(RailKind, f32); 5] = [
            (RailKind::Runway, 0.32),
            (RailKind::Freeform, 0.22),
            (RailKind::Scoop, 0.16),
            (RailKind::Wave, 0.12),
            (RailKind::Kicker, 0.18),
        ];
        const ORBIT: [(RailKind, f32); 6] = [
            (RailKind::Loop, 0.26),
            (RailKind::Freeform, 0.22),
            (RailKind::DoubleLoop, 0.20),
            (RailKind::Corkscrew, 0.12),
            (RailKind::Scoop, 0.06),
            (RailKind::Kicker, 0.14),
        ];
        const COMET: [(RailKind, f32); 6] = [
            (RailKind::Scoop, 0.26),
            (RailKind::Freeform, 0.24),
            (RailKind::Runway, 0.20),
            (RailKind::Wave, 0.14),
            (RailKind::Swoop, 0.08),
            (RailKind::DiveBomb, 0.08),
        ];
        // The Solar Storm throws things about, the Milky Way is long doodles to hang on to,
        // and the North Star keeps a few ways back down.
        const STORM: [(RailKind, f32); 6] = [
            (RailKind::Freeform, 0.28),
            (RailKind::Kicker, 0.22),
            (RailKind::Loop, 0.16),
            (RailKind::Scoop, 0.14),
            (RailKind::Swoop, 0.12),
            (RailKind::DiveBomb, 0.08),
        ];
        const MILKY: [(RailKind, f32); 5] = [
            (RailKind::Freeform, 0.62),
            (RailKind::Runway, 0.12),
            (RailKind::Wave, 0.12),
            (RailKind::DoubleLoop, 0.06),
            (RailKind::DiveBomb, 0.08),
        ];
        const STAR: [(RailKind, f32); 6] = [
            (RailKind::Freeform, 0.34),
            (RailKind::Scoop, 0.16),
            (RailKind::Loop, 0.16),
            (RailKind::Runway, 0.12),
            (RailKind::DiveBomb, 0.12),
            (RailKind::Swoop, 0.10),
        ];
        const WEIGHTS: [(RailKind, f32); 10] = [
            (RailKind::Freeform, 0.34),
            (RailKind::Corkscrew, 0.03),
            (RailKind::Scoop, 0.12),
            (RailKind::Loop, 0.13),
            (RailKind::Kicker, 0.10),
            (RailKind::Runway, 0.08),
            (RailKind::Wave, 0.07),
            (RailKind::DoubleLoop, 0.06),
            (RailKind::Swoop, 0.04),
            (RailKind::DiveBomb, 0.03),
        ];
        let weights: &[(RailKind, f32)] = match band {
            BAND_JET => &JET,
            BAND_ORBIT => &ORBIT,
            BAND_COMET => &COMET,
            BAND_STORM => &STORM,
            BAND_MILKY => &MILKY,
            BAND_STAR => &STAR,
            _ => &WEIGHTS,
        };
        let mut roll = self.rng.next_f32();
        for &(kind, weight) in weights {
            if roll < weight {
                return kind;
            }
            roll -= weight;
        }
        RailKind::Scoop
    }

    /// Lay one rail of `kind` for altitude `band`, starting at `(x0, y0)`.
    fn build_rail(&mut self, band: usize, kind: RailKind, x0: f32, y0: f32) -> StarRail {
        // Rails grow with altitude: `unit` is the length of a plain scoop in this band.
        let scale = BAND_SCALE[band.min(BANDS - 1)];
        // Low Orbit's loops are huge.
        let loop_scale = scale.powf(0.8) * if band == BAND_ORBIT { 1.7 } else { 1.0 };
        let unit = 21.0 * scale;
        let id = self.alloc_rail_id();
        let rng = &mut self.rng;
        let mut path;
        match kind {
            RailKind::Scoop | RailKind::Kicker => {
                let (len, from, to) = if kind == RailKind::Scoop {
                    (
                        unit * rng.range_f32(0.8, 1.35),
                        rng.range_f32(-0.25, 0.05),
                        rng.range_f32(0.5, 1.05),
                    )
                } else {
                    (
                        unit * rng.range_f32(0.55, 0.8),
                        rng.range_f32(0.0, 0.25),
                        rng.range_f32(1.15, 1.42),
                    )
                };
                path = RailPath::new(Vec2::new(x0, y0), from);
                path.bend(from + (to - from) * 0.68, len * 0.68)
                    .lip()
                    .bend(to, len * 0.32);
            }
            RailKind::Runway => {
                path = RailPath::new(Vec2::new(x0, y0), rng.range_f32(-0.06, 0.08));
                path.line(unit * rng.range_f32(1.8, 3.0))
                    .lip()
                    .bend(rng.range_f32(0.15, 0.45), unit * 0.45);
            }
            RailKind::Loop => {
                let radius = 3.3 * loop_scale * rng.range_f32(0.85, 1.3);
                path = RailPath::new(Vec2::new(x0, y0), rng.range_f32(-0.1, 0.12));
                path.line(unit * 0.3)
                    .loop_the_loop(radius)
                    .line(unit * 0.2)
                    .lip()
                    .bend(rng.range_f32(0.45, 1.25), unit * rng.range_f32(0.35, 0.5));
            }
            RailKind::DoubleLoop => {
                let radius = 3.3 * loop_scale * rng.range_f32(0.9, 1.25);
                let second = radius * rng.range_f32(0.65, 0.9);
                path = RailPath::new(Vec2::new(x0, y0), rng.range_f32(-0.05, 0.1));
                path.line(unit * 0.25)
                    .loop_the_loop(radius)
                    .line(radius + second + unit * 0.15)
                    .loop_the_loop(second)
                    .line(unit * 0.15)
                    .lip()
                    .bend(rng.range_f32(0.6, 1.2), unit * 0.4);
            }
            RailKind::Corkscrew => {
                let radius = 3.6 * loop_scale * rng.range_f32(0.95, 1.2);
                path = RailPath::new(Vec2::new(x0, y0), rng.range_f32(0.0, 0.1));
                path.line(unit * 0.25)
                    .loop_the_loop(radius)
                    .line(radius * 1.8)
                    .loop_the_loop(radius * 0.78)
                    .line(radius * 1.4)
                    .loop_the_loop(radius * 0.6)
                    .line(unit * 0.15)
                    .lip()
                    .bend(rng.range_f32(0.7, 1.2), unit * 0.45);
            }
            RailKind::Wave => {
                let pitch = rng.range_f32(0.35, 0.55);
                let hump = unit * rng.range_f32(0.4, 0.55);
                path = RailPath::new(Vec2::new(x0, y0), pitch);
                path.bend(-pitch, hump)
                    .bend(pitch, hump)
                    .bend(-pitch * 0.8, hump)
                    .lip()
                    .bend(rng.range_f32(0.6, 1.05), hump);
            }
            RailKind::Swoop => {
                path = RailPath::new(Vec2::new(x0, y0 + unit * 0.6), 0.05);
                path.bend(-0.8, unit * 0.4)
                    .line(unit * rng.range_f32(0.3, 0.6))
                    .lip()
                    .bend(rng.range_f32(0.8, 1.3), unit * rng.range_f32(0.6, 0.8));
            }
            RailKind::DiveBomb => {
                path = RailPath::new(Vec2::new(x0, y0 + unit * 0.5), 0.15);
                path.bend(-0.6, unit * 0.45)
                    .line(unit * rng.range_f32(0.1, 0.3))
                    .lip()
                    .bend(rng.range_f32(-0.55, -0.25), unit * 0.4);
            }
            RailKind::Freeform => {
                // The tightest corner a doodle takes, and the most loops it packs in.
                let tightest = 2.6 * loop_scale;
                let pieces = rng.range_f32(3.0, 6.99) as usize + if band == BAND_MILKY { 2 } else { 0 };
                let mut loops = 0;
                path = RailPath::new(Vec2::new(x0, y0), rng.range_f32(-0.3, 0.4));
                for _ in 0..pieces {
                    let roll = rng.next_f32();
                    let radius = 3.0 * loop_scale * rng.range_f32(0.7, 1.4);
                    // Loops only start from somewhere near level, so they read as loops.
                    let can_loop = path.heading.abs() < 0.5 && loops < 3;
                    if roll < 0.14 && can_loop {
                        path.loop_the_loop(radius).line(radius * rng.range_f32(0.8, 1.6));
                        loops += 1;
                    } else if roll < 0.24 && can_loop {
                        path.dip_loop(radius).line(radius * rng.range_f32(0.8, 1.6));
                        loops += 1;
                    } else if roll < 0.33 && can_loop {
                        path.curl(2, radius * 1.25, radius * 0.6).line(radius);
                        loops += 2;
                    } else if roll < 0.45 {
                        path.line(unit * rng.range_f32(0.15, 0.4));
                    } else {
                        let to = rng.range_f32(-0.95, 1.05);
                        let len = unit * rng.range_f32(0.25, 0.6);
                        path.bend(to, len.max((to - path.heading).abs() * tightest));
                    }
                }
                // Most end in a launch; some just point at the sea.
                let exit = if rng.next_f32() < 0.18 {
                    rng.range_f32(-0.6, -0.25)
                } else {
                    rng.range_f32(0.35, 1.35)
                };
                let len = (unit * rng.range_f32(0.45, 0.7)).max((exit - path.heading).abs() * tightest);
                path.lip().bend(exit, len);
            }
        }
        path.finish(id, band as u8, kind)
    }

    fn stream_rails(&mut self) {
        let active_id = match self.motion {
            MotionState::Rail { rail_id } => Some(rail_id),
            _ => None,
        };
        let prune_x = self.pos.x - 40.0;
        self.rails.retain(|r| r.max.x >= prune_x || active_id == Some(r.id));

        let horizon = self.pos.x + 340.0;
        for band in 0..BANDS {
            while self.band_cursor[band] < horizon {
                let x0 = self.band_cursor[band];
                let (y_lo, y_hi) = BAND_ALTITUDE[band];
                let (gap_lo, gap_hi) = BAND_SPACING[band];
                let y0 = self.rng.range_f32(y_lo, y_hi);
                let spacing = self.rng.range_f32(gap_lo, gap_hi);
                let kind = self.roll_rail_kind(band);
                let mut rail = self.build_rail(band, kind, x0, y0);
                rail.charged = self.rng.next_f32() < THUNDER_CHANCE[band];
                if band == BAND_COMET {
                    rail.drift = self.rng.range_f32(COMET_DRIFT.0, COMET_DRIFT.1);
                }
                let (end, mut far_x) = (rail.end(), rail.max.x);
                let climbs = rail.end_angle() > 0.4;
                self.rails.push(rail);

                // Band 2 Aurora Ribbon: occasional 2-rail ascending cascade!
                if band == 2 && climbs && self.rng.next_f32() < 0.38 {
                    let gap = self.rng.range_f32(18.0, 30.0);
                    let rise = self.rng.range_f32(12.0, 20.0);
                    let next = self.build_rail(band, RailKind::Scoop, end.x + gap, (end.y + rise).min(92.0));
                    far_x = far_x.max(next.max.x);
                    self.rails.push(next);
                }
                self.band_cursor[band] = far_x + spacing;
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
        self.water_time = 0.0;
        self.trick_lockout = 0.0;
        self.trick_poise = 0.0;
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
        self.current_rail().map(|r| self.rail_s / r.len()).unwrap_or(0.0)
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

    /// True when mid-spin and too misaligned to snap onto a Star Rail or Skim.
    pub fn is_mid_flip_blocked(&self) -> bool {
        self.flipping && self.align_err() > 0.38
    }

    /// Revolutions completed in the current Spin & Stick maneuver (`0.0..=3.22`).
    pub fn spin_turns(&self) -> f32 {
        self.flip_angle / TAU
    }

    /// Which full-rotation tier (`1` = 360°, `2` = 720°, `3` = 1080°) the active spin is targeting.
    pub fn next_spin_target(&self) -> u32 {
        let turns = self.spin_turns();
        if turns <= 1.0 + STICK_LATE_TOL {
            1
        } else if turns <= 2.0 + STICK_LATE_TOL {
            2
        } else {
            MAX_TRICK_SPINS
        }
    }

    /// Returns `Some((spins, perfect))` when an active Spin & Stick is inside its Gold Stick window.
    pub fn trick_stick_zone(&self) -> Option<(u32, bool)> {
        if self.motion != MotionState::Air || !self.flipping {
            return None;
        }
        let turns = self.spin_turns();
        for k in 1..=MAX_TRICK_SPINS {
            let kf = k as f32;
            if turns >= kf - STICK_EARLY_TOL && turns <= kf + STICK_LATE_TOL {
                let perfect = (turns - kf).abs() <= STICK_PERFECT_TOL;
                return Some((k, perfect));
            }
        }
        None
    }

    /// True near the weightless zenith of an airborne arc where tricks earn an Apex bonus.
    pub fn in_apex_window(&self) -> bool {
        if self.motion != MotionState::Air || self.pos.y < 4.5 {
            return false;
        }
        let vy_tol = 4.8 + 0.02 * self.pos.y.min(180.0);
        self.vel.y.abs() <= vy_tol
    }

    /// True when the Apex Zenith glow is active and unclaimed on this air arc.
    pub fn can_claim_apex(&self) -> bool {
        self.in_apex_window() && !self.arc_apex_used
    }

    /// True in the final upward breach window under water where Left queues a Breach Spin.
    pub fn in_breach_window(&self) -> bool {
        self.motion == MotionState::Water && self.pos.y > -2.0 && self.vel.y > 0.0
    }

    /// True when on a Star Rail in the mid-rail Star Crystal sweet spot (`0.38..=0.62`).
    pub fn in_rail_star_pop_zone(&self) -> bool {
        if !self.on_rail() || self.rail_time < RAIL_POP_GRACE {
            return false;
        }
        let u = self.rail_progress();
        (RAIL_STAR_POP_MIN_U..=RAIL_STAR_POP_MAX_U).contains(&u)
    }

    /// True when on a Star Rail in its golden Super Lip Launch zone.
    pub fn in_rail_lip_zone(&self) -> bool {
        self.rail_time >= RAIL_GRACE && self.current_rail().is_some_and(|r| self.rail_s >= r.lip_s())
    }

    /// True when on a Star Rail's white-hot tip, where a launch is a Mega Lip.
    pub fn in_rail_tip_zone(&self) -> bool {
        self.rail_time >= RAIL_GRACE
            && self
                .current_rail()
                .is_some_and(|r| self.rail_s >= r.tip_s_at(self.rail_speed))
    }

    /// The gimmick of the air the yeti is in right now.
    pub fn zone(&self) -> Zone {
        Zone::at(self.pos.y)
    }

    /// Seconds it would take to fall to the sea after launching off the very end of `rail` at
    /// `speed`.
    pub fn lip_fall_time(rail: &StarRail, speed: f32) -> f32 {
        let end = rail.end();
        fall_time(end.y, (rail.end_angle().sin() * speed).min(climb_limit(end.y)))
    }

    /// Where the yeti will be `t` seconds from now if it just flies (gravity only), for arc
    /// previews.
    pub fn arc_point(&self, t: f32) -> Vec2 {
        self.pos + self.vel * t - Vec2::new(0.0, 0.5 * gravity_at(self.pos.y) * t * t)
    }

    /// Seconds it would take to reach the sea by letting go of everything right now. Letting
    /// go of a rail flings the yeti wherever the rail points, which may be up.
    pub fn time_to_sea(&self) -> f32 {
        match self.motion {
            MotionState::Water | MotionState::Skim => 0.0,
            MotionState::Air => self.time_to_splash(),
            MotionState::Rail { .. } => fall_time(self.pos.y, self.heading.sin() * self.rail_speed),
        }
    }

    /// Seconds until the sea for a yeti that hangs on to the rail it is riding all the way to
    /// the end of its lip (0 when not on a rail).
    pub fn ride_out_time(&self) -> f32 {
        self.current_rail().map_or(0.0, |rail| {
            let speed = self.rail_speed.max(CRUISE);
            (rail.len() - self.rail_s) / speed + Self::lip_fall_time(rail, speed + MEGA_LIP_BOOST)
        })
    }

    /// Seconds to spare if the yeti dropped for the sea right now with Krampus on its tail.
    /// Negative means he wins the race. `None` when he is not hunting.
    pub fn dive_margin(&self) -> Option<f32> {
        self.krampus.hunting.then(|| self.krampus.fuse - self.time_to_sea())
    }

    /// The extra share of the bank a clean dive would earn right now for cutting it close.
    pub fn close_shave_bonus(&self) -> f32 {
        if !self.krampus.hunting {
            return 0.0;
        }
        CLOSE_SHAVE_BONUS * (1.0 - self.krampus.fuse / CLOSE_SHAVE_WINDOW).clamp(0.0, 1.0)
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
        fall_time(self.pos.y, self.vel.y)
    }

    /// Vertical capture half-tolerance for snapping onto a Star Rail at current speed.
    pub fn rail_capture_tol(&self) -> f32 {
        2.6 + 0.03 * self.speed()
    }

    /// Vertical capture height above water for snapping into a Water Skim at current speed.
    pub fn skim_capture_height(&self) -> f32 {
        2.8 + 0.04 * self.speed()
    }

    /// Finds the closest un-ridden Star Rail currently inside capture bounds (ignoring
    /// lockout/flip), and the arc length along it where the yeti would lock on.
    pub fn rail_catch(&self) -> Option<(&StarRail, f32)> {
        if self.motion != MotionState::Air {
            return None;
        }
        let tol = self.rail_capture_tol();
        let mut best: Option<(&StarRail, f32, f32)> = None;
        for rail in &self.rails {
            if rail.ridden {
                continue;
            }
            if let Some((s, dist)) = rail.capture_at(self.pos, tol)
                && best.map(|(_, _, d)| dist < d).unwrap_or(true)
            {
                best = Some((rail, s, dist));
            }
        }
        best.map(|(r, s, _)| (r, s))
    }

    /// The closest un-ridden Star Rail currently inside capture bounds (ignoring lockout/flip).
    pub fn rail_in_capture_range(&self) -> Option<&StarRail> {
        self.rail_catch().map(|(r, _)| r)
    }

    /// Returns the Star Rail that pressing right now would immediately snap onto.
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

    /// True if pressing right now would snap into a Water Skim.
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
            && (self.time_to_splash() <= SKIM_TIME_WINDOW || self.pos.y <= self.skim_capture_height())
    }

    /// True while a held button is still reaching for something to grab.
    pub fn reaching(&self) -> bool {
        self.grip && self.grip_live && self.motion == MotionState::Air
    }

    /// How fast the heat clock runs right now: slow up by the North Star.
    pub fn clock_rate(&self) -> f32 {
        if self.motion != MotionState::Water && self.zone() == Zone::NorthStar {
            NORTH_STAR_CLOCK
        } else {
            1.0
        }
    }

    /// The button goes down. In the air the yeti reaches out for [`REACH_WINDOW`] seconds,
    /// grabs the first Star Rail or wave that comes within range, and hangs on to it for as
    /// long as the button stays down.
    pub fn press(&mut self) -> TapOutcome {
        if !self.running() || self.grip {
            return TapOutcome::Ignored;
        }
        self.grip = true;
        self.grip_live = false;
        self.grip_time = 0.0;
        match self.motion {
            // No-op underwater: does not pre-arm sky rails.
            MotionState::Water => TapOutcome::Ignored,
            MotionState::Air => {
                if self.phase == Phase::Final {
                    // Nothing can be grabbed on the final dive; ignore cleanly, no wobble.
                    return TapOutcome::Ignored;
                }
                if self.affix_lockout > 0.0 {
                    // Anti-spam lockout penalty + Air-Brake Stumble; the press is wasted.
                    self.affix_lockout = (self.affix_lockout + AFFIX_LOCKOUT_SPAM_ADD).min(AFFIX_LOCKOUT_MAX);
                    self.vel *= 0.94;
                    self.wobble = (self.wobble - 0.50).clamp(-0.78, 0.78);
                    self.line_fumbles += 1;
                    self.events.push(SurfEvent::AffixLockout { pos: self.pos });
                    return TapOutcome::Blocked;
                }
                self.grip_live = true;
                if self.try_grab() {
                    TapOutcome::Blocked
                } else {
                    TapOutcome::Accepted
                }
            }
            // Let go and caught it again before it slipped away: the ride goes on.
            MotionState::Rail { .. } | MotionState::Skim => TapOutcome::Accepted,
        }
    }

    /// The button comes up: fly off the rail wherever it points, or pop off the wave. Letting
    /// go in the first instant of a ride takes effect once the grace period is over, and
    /// letting go of a press that has not grabbed anything yet is a whiff.
    pub fn release(&mut self) -> TapOutcome {
        if !self.grip {
            return TapOutcome::Ignored;
        }
        let reaching = self.reaching();
        self.grip = false;
        self.grip_live = false;
        if !self.running() {
            return TapOutcome::Ignored;
        }
        if reaching {
            self.whiff();
            return TapOutcome::Blocked;
        }
        match self.motion {
            MotionState::Rail { rail_id } if self.rail_time >= RAIL_GRACE => {
                self.let_go_of_rail(rail_id);
                TapOutcome::Accepted
            }
            MotionState::Skim if self.skim_time >= SKIM_GRACE => {
                self.launch_from_skim(false);
                TapOutcome::Accepted
            }
            _ => TapOutcome::Ignored,
        }
    }

    /// The press found nothing to grab: stumble, and no grabbing anything for a while.
    fn whiff(&mut self) {
        self.grip_live = false;
        self.affix_lockout = AFFIX_LOCKOUT_WHIFF;
        self.wobble = (self.wobble + 0.25).clamp(-0.78, 0.78);
        self.line_fumbles += 1;
        self.events.push(SurfEvent::AffixWhiff { pos: self.pos });
    }

    /// [`Self::press`] or [`Self::release`], whichever `held` asks for.
    pub fn set_hold(&mut self, held: bool) -> TapOutcome {
        if held { self.press() } else { self.release() }
    }

    /// Process a discrete tap of the (switched off) trick button.
    pub fn trick_tap(&mut self) -> TapOutcome {
        if !self.running() {
            return TapOutcome::Ignored;
        }
        self.handle_trick_tap()
    }

    fn handle_trick_tap(&mut self) -> TapOutcome {
        match self.motion {
            MotionState::Water => {
                if self.water_time < WATER_TRICK_GRACE {
                    // Brief post-splash grace so a late stick tap at water contact doesn't double-punish.
                    return TapOutcome::Ignored;
                }
                if self.trick_lockout > 0.0 {
                    self.trick_lockout = (self.trick_lockout + TRICK_LOCKOUT_SPAM_ADD).min(TRICK_LOCKOUT_MAX);
                    self.events.push(SurfEvent::TrickLockout { pos: self.pos });
                    return TapOutcome::Blocked;
                }
                if self.in_breach_window() {
                    if self.breach_flip_queued {
                        TapOutcome::Ignored
                    } else {
                        self.breach_flip_queued = true;
                        TapOutcome::Accepted
                    }
                } else {
                    // Tapping early deep underwater whiffs instead of silently absorbing mash.
                    self.trick_lockout = TRICK_LOCKOUT_FUMBLE;
                    self.events.push(SurfEvent::TrickWhiff { pos: self.pos });
                    TapOutcome::Blocked
                }
            }
            MotionState::Air => {
                if self.flipping {
                    if self.spin_time <= 0.04 {
                        // Brief hardware/touch double-bounce debounce.
                        return TapOutcome::Ignored;
                    }
                    if let Some((spins, perfect)) = self.trick_stick_zone() {
                        // BEAT 2: STICK THE SPIN ON GOLD!
                        let apex = !self.arc_apex_used && (self.spin_saw_apex || self.in_apex_window());
                        if apex {
                            self.arc_apex_used = true;
                        }
                        self.flipping = false;
                        self.flip_angle = 0.0;
                        self.spin_time = 0.0;
                        self.spin_saw_apex = false;
                        self.trick_poise = TRICK_POISE_TIME;
                        self.heading = self.vel.y.atan2(self.vel.x);
                        self.wobble = 0.0;

                        let (base_pts, base_mult, base_style) = match spins {
                            1 => (110.0_f32, 0.10_f32, 2.5_f32),
                            2 => (240.0, 0.25, 4.5),
                            _ => (520.0, 0.55, 6.5),
                        };
                        let (fresh_pts, fresh_mult, stale) = match self.arc_tricks {
                            0 => (1.00_f32, 1.00_f32, false),
                            1 => (0.55, 0.30, false),
                            _ => (0.20, 0.00, true),
                        };
                        let perf_scale = if perfect { 1.20 } else { 1.0 };
                        let apex_scale = if apex { 1.35 } else { 1.0 };
                        let pts = (base_pts * perf_scale * apex_scale * fresh_pts).round() as u32;
                        let mut mult_add = base_mult * fresh_mult;
                        if perfect && !stale {
                            mult_add += 0.05 * fresh_mult;
                        }
                        if apex && !stale {
                            mult_add += 0.15 * fresh_mult;
                        }

                        self.combo_pts += pts as f32;
                        self.combo_mult = (self.combo_mult + mult_add).min(MAX_COMBO_MULT);
                        self.jump_flips += spins;
                        self.jump_tricks += 1;
                        self.total_flips += spins;
                        self.total_tricks += 1;
                        if perfect {
                            self.perfect_sticks += 1;
                        }
                        if apex {
                            self.apex_tricks += 1;
                        }
                        self.arc_tricks += 1;

                        let mut style_add = base_style * fresh_pts;
                        if perfect {
                            style_add += 1.2;
                        }
                        if apex {
                            style_add += 1.5;
                        }
                        self.line_style += style_add;

                        self.events.push(SurfEvent::TrickStick {
                            pos: self.pos,
                            spins,
                            perfect,
                            apex,
                            stale,
                            points: pts,
                        });
                        TapOutcome::Accepted
                    } else {
                        // Tapping off-gold aborts the spin into a fumble + Trick lockout!
                        self.flipping = false;
                        self.flip_angle = 0.0;
                        self.spin_time = 0.0;
                        self.spin_saw_apex = false;
                        self.trick_lockout = TRICK_LOCKOUT_FUMBLE;
                        self.vel *= 0.96;
                        self.wobble = (self.wobble - 0.44).clamp(-0.78, 0.78);
                        self.line_fumbles += 1;
                        self.events.push(SurfEvent::TrickFumble { pos: self.pos });
                        TapOutcome::Blocked
                    }
                } else if self.trick_lockout > 0.0 {
                    // Anti-mash Trick lockout stumble (mirrors AffixLockout).
                    self.trick_lockout = (self.trick_lockout + TRICK_LOCKOUT_SPAM_ADD).min(TRICK_LOCKOUT_MAX);
                    self.vel *= 0.95;
                    self.wobble = (self.wobble - 0.45).clamp(-0.78, 0.78);
                    self.line_fumbles += 1;
                    self.events.push(SurfEvent::TrickLockout { pos: self.pos });
                    TapOutcome::Blocked
                } else if self.trick_poise > 0.0 {
                    // Brief stomp-pose poise hold after a clean stick.
                    TapOutcome::Ignored
                } else {
                    // BEAT 1: INITIATE SPIN & STICK!
                    self.flipping = true;
                    self.flip_angle = 0.0;
                    self.spin_time = 0.0;
                    self.spin_saw_apex = self.can_claim_apex();
                    self.events.push(SurfEvent::TrickStart {
                        pos: self.pos,
                        apex: self.spin_saw_apex,
                    });
                    TapOutcome::Accepted
                }
            }
            MotionState::Rail { .. } => {
                if self.rail_time < RAIL_POP_GRACE {
                    return TapOutcome::Ignored;
                }
                let star_pop = self.in_rail_star_pop_zone();
                // STAR POP (mid-rail star crystal) vs tactical RAIL POP: vertical lift into Spin & Stick!
                let new_vx = (self.vel.x * if star_pop { 1.02 } else { 1.01 }).max(10.0);
                let mut new_vy = if star_pop {
                    (self.vel.y + 11.5).max(16.5)
                } else {
                    (self.vel.y + 8.0).max(13.5)
                };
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
                self.spin_time = 0.0;
                self.spin_saw_apex = false;
                self.trick_poise = 0.0;
                self.trick_lockout = 0.0;
                self.arc_tricks = 0;
                self.arc_apex_used = false;
                self.grip_live = false;

                let (pts, mult_add, style_add) = if star_pop {
                    self.star_pops += 1;
                    (300u32, 0.60_f32, 2.2_f32)
                } else {
                    (120u32, 0.25_f32, 1.0_f32)
                };
                self.combo_pts += pts as f32;
                self.combo_mult = (self.combo_mult + mult_add).min(MAX_COMBO_MULT);
                self.line_style += style_add;
                self.rail_pops += 1;
                self.events.push(SurfEvent::RailPopFlip {
                    pos: self.pos,
                    star_pop,
                    points: pts,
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

    /// Let go of the rail being ridden: a Mega Lip off the white-hot tip, a Super Lip off the
    /// gold, and anywhere else a fling along whichever way the rail points.
    fn let_go_of_rail(&mut self, rail_id: u32) {
        let Some(rail) = self.rail_by_id(rail_id) else {
            self.motion = MotionState::Air;
            return;
        };
        let in_lip = self.rail_s >= rail.lip_s();
        let (in_tip, charged) = (self.rail_s >= rail.tip_s_at(self.rail_speed), rail.charged);
        let tier_boost = LIP_BOOST_PER_TIER * rail.tier as f32;
        let (end_angle, here_angle) = (rail.end_angle(), rail.angle_at(self.rail_s));
        self.flipping = false;
        self.flip_angle = 0.0;
        self.spin_time = 0.0;
        self.spin_saw_apex = false;
        if in_tip {
            // MEGA LIP: held on to the white-hot tip. Biggest launch, and Krampus eats sparks.
            self.leave_rail(
                end_angle,
                MEGA_LIP_BOOST + tier_boost + if charged { THUNDERCLAP_BOOST } else { 0.0 },
            );
            self.combo_pts += MEGA_LIP_POINTS as f32;
            self.combo_mult = (self.combo_mult + MEGA_LIP_MULT).min(MAX_COMBO_MULT);
            self.line_style += 2.6;
            self.super_lips += 1;
            self.mega_lips += 1;
            self.kick_krampus(KRAMPUS_MEGA_KICK);
            self.events.push(SurfEvent::RailLaunch {
                pos: self.pos,
                super_lip: true,
                mega: true,
                speed: self.vel.length(),
                points: MEGA_LIP_POINTS,
            });
            if charged {
                // THUNDERCLAP: the Thunder Rail pays out double.
                let before = self.unbanked_value();
                self.combo_pts *= 2.0;
                self.thunderclaps += 1;
                self.kick_krampus(KRAMPUS_THUNDER_KICK);
                self.events.push(SurfEvent::Thunderclap {
                    pos: self.pos,
                    bonus: self.unbanked_value() - before,
                });
            }
        } else if in_lip {
            // SUPER LIP LAUNCH: fired off the end of the lip, wherever this rail aims it.
            self.leave_rail(end_angle, SUPER_LIP_BOOST + tier_boost);
            self.combo_pts += 300.0;
            self.combo_mult = (self.combo_mult + 0.5).min(MAX_COMBO_MULT);
            self.line_style += 1.6;
            self.super_lips += 1;
            self.events.push(SurfEvent::RailLaunch {
                pos: self.pos,
                super_lip: true,
                mega: false,
                speed: self.vel.length(),
                points: 300,
            });
        } else {
            // FLING: let go early and fly wherever the rail points right now: straight up off
            // the side of a loop, or straight down at the sea off a dive.
            let rising = here_angle.sin() >= RAIL_FLING_MIN_RISE;
            let bailed = self.rail_time < RAIL_BAIL_TIME;
            self.leave_rail(here_angle, if rising { 3.0 } else { 0.0 });
            if rising {
                self.combo_pts += 80.0;
                self.events.push(SurfEvent::RailLaunch {
                    pos: self.pos,
                    super_lip: false,
                    mega: false,
                    speed: self.vel.length(),
                    points: 80,
                });
            } else {
                self.events.push(SurfEvent::RailDrop { pos: self.pos });
            }
            if bailed {
                // Barely touched it: no grabbing the next one straight away.
                self.affix_lockout = AFFIX_LOCKOUT_EARLY_DROP;
            }
        }
    }

    /// Hold Krampus up by `seconds`, less the longer the chase has run.
    fn kick_krampus(&mut self, seconds: f32) {
        if self.krampus.hunting {
            let k = &mut self.krampus;
            let fade = KRAMPUS_KICK_HALF_LIFE / (KRAMPUS_KICK_HALF_LIFE + k.chase_time);
            k.fuse = (k.fuse + seconds * fade).min(k.fuse.max(KRAMPUS_FUSE));
        }
    }

    /// Fly off the current rail along `angle` with `boost` m/s on top of the grind speed.
    /// The yeti always keeps drifting rightward, even when a loop points it backwards, and a
    /// comet slings its own speed on top.
    fn leave_rail(&mut self, angle: f32, boost: f32) {
        let speed = (self.rail_speed + boost).min(MAX_SPEED);
        let mut v = Vec2::from_angle(angle) * speed;
        v.x = v.x.abs().max(4.0);
        let cap = climb_limit(self.pos.y);
        if v.y > cap {
            // Nothing is thrown straight up through the high sky: the climb goes into speed.
            v.y = cap;
            v.x = (speed * speed - v.y * v.y).max(100.0).sqrt();
        }
        let sling = self.current_rail().map_or(0.0, |r| r.drift);
        if sling > 0.0 {
            v.x += sling;
            self.comet_slings += 1;
            self.events.push(SurfEvent::CometSling {
                pos: self.pos,
                speed: sling,
            });
        }
        self.vel = v;
        self.heading = v.y.atan2(v.x);
        self.motion = MotionState::Air;
    }

    fn launch_from_skim(&mut self, with_flip: bool) {
        let crest = self.in_skim_crest_zone();
        let spd = self.vel.length();
        // Distinct roles: Right = maximum-speed Crest Launch into high rails;
        // Left = moderate-boost Crest/Wave Spin straight into Spin & Stick!
        let (boost, pts, angle) = if crest && !with_flip {
            self.combo_mult = (self.combo_mult + 1.0).min(MAX_COMBO_MULT);
            self.crest_launches += 1;
            self.line_style += 2.2;
            (14.0, 350u32, 1.08)
        } else if crest && with_flip {
            self.combo_mult = (self.combo_mult + 0.75).min(MAX_COMBO_MULT);
            self.crest_launches += 1;
            self.line_style += 1.8;
            (7.0, 280u32, 0.94)
        } else if with_flip {
            (1.5, 90u32, 0.92)
        } else {
            (3.0, 60u32, 0.98)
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
        self.arc_tricks = 0;
        self.arc_apex_used = false;
        self.trick_poise = 0.0;
        self.trick_lockout = 0.0;
        self.grip_live = false;
        self.combo_pts += pts as f32;
        if with_flip {
            self.flipping = true;
            self.flip_angle = 0.0;
            self.spin_time = 0.0;
            self.spin_saw_apex = false;
        } else {
            self.flipping = false;
            self.flip_angle = 0.0;
            self.spin_time = 0.0;
            self.spin_saw_apex = false;
        }
        self.events.push(SurfEvent::SkimLaunch {
            pos: self.pos,
            crest,
            with_flip,
            points: pts,
            speed: new_speed,
        });
    }

    /// With the button held, snaps onto a Star Rail or Water Skim in reach; returns `true` if a
    /// mid-flip clank occurred.
    fn try_grab(&mut self) -> bool {
        if self.motion != MotionState::Air || !self.grip_live || self.affix_lockout > 0.0 {
            return false;
        }
        let speed = self.speed();

        // Check mid-flip block first: reaching for a Star Rail while mid-spin clanks!
        if self.is_mid_flip_blocked() {
            if self.phase != Phase::Final && self.rail_in_capture_range().is_some() {
                self.grip_live = false;
                self.affix_lockout = AFFIX_LOCKOUT_WHIFF;
                self.vel *= 0.94;
                self.wobble = (self.wobble + 0.30).clamp(-0.78, 0.78);
                self.line_fumbles += 1;
                self.events.push(SurfEvent::RailClank { pos: self.pos });
                return true;
            }
            return false;
        }

        // 1. Star Rail Snap (disabled in Final phase so the heat finishes cleanly on water contact).
        if self.phase != Phase::Final
            && let Some((rail, rail_s)) = self.rail_catch()
        {
            let (rail_id, tier, kind, charged) = (rail.id, rail.tier, rail.kind, rail.charged);
            let (rail_pos, rail_angle) = (rail.point_at(rail_s), rail.angle_at(rail_s));
            let loops_behind = rail.loop_marks().iter().filter(|&&m| m <= rail_s).count() as u32;
            if let Some(r) = self.rails.iter_mut().find(|r| r.id == rail_id) {
                r.ridden = true;
            }
            let tight = self.grip_time <= STAR_LOCK_WINDOW;
            let boost = if tight { 6.0 } else { 3.0 };
            let pts = if tight { 280u32 } else { 150u32 };
            let new_speed = (speed.max(CRUISE + 4.0) + boost).min(MAX_SPEED);

            self.motion = MotionState::Rail { rail_id };
            self.pos = rail_pos;
            self.heading = rail_angle;
            self.rail_s = rail_s;
            self.rail_loops = loops_behind;
            self.rail_speed = new_speed;
            self.vel = Vec2::from_angle(self.heading) * new_speed;
            self.rail_time = 0.0;
            self.flipping = false;
            self.flip_angle = 0.0;
            self.spin_time = 0.0;
            self.spin_saw_apex = false;
            self.trick_poise = 0.0;
            self.trick_lockout = 0.0;
            self.arc_tricks = 0;
            self.arc_apex_used = false;
            self.grip_live = false;
            self.wobble = 0.0;

            self.combo_pts += pts as f32;
            self.combo_mult = (self.combo_mult + 0.5).min(MAX_COMBO_MULT);
            self.line_style += if tight { 3.2 } else { 2.0 };
            self.consecutive_skims = 0;
            self.jump_rails += 1;
            self.total_rails += 1;
            self.arc_apex = self.arc_apex.max(self.pos.y);
            self.line_apex = self.line_apex.max(self.pos.y);
            self.max_apex = self.max_apex.max(self.pos.y);
            self.check_landmarks();

            self.events.push(SurfEvent::RailSnap {
                pos: self.pos,
                tier,
                kind,
                tight,
                charged,
                points: pts,
            });
            return false;
        }

        // 2. Water Skim Snap (disabled in Final phase so the heat always terminates cleanly).
        if self.phase != Phase::Final
            && self.vel.y < 0.0
            && self.arc_apex >= 3.5
            && self.pos.y >= 0.0
            && (self.time_to_splash() <= SKIM_TIME_WINDOW || self.pos.y <= self.skim_capture_height())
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
            self.spin_time = 0.0;
            self.spin_saw_apex = false;
            self.trick_poise = 0.0;
            self.trick_lockout = 0.0;
            self.arc_tricks = 0;
            self.arc_apex_used = false;
            self.grip_live = false;
            self.wobble = 0.0;
            self.consecutive_skims += 1;
            self.jump_skims += 1;
            self.total_skims += 1;
            if self.consecutive_skims <= 2 {
                self.combo_pts += 100.0;
                self.combo_mult = (self.combo_mult + 0.5).min(MAX_COMBO_MULT);
                self.line_style += 1.2;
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
            self.time_left -= dt * self.clock_rate();
            if self.time_left <= 0.0 {
                self.time_left = 0.0;
                if self.motion != MotionState::Water {
                    self.phase = Phase::Final;
                    self.grip_live = false;
                } else {
                    self.finish();
                    return;
                }
            }
        }

        if self.affix_lockout > 0.0 {
            self.affix_lockout = (self.affix_lockout - dt).max(0.0);
        }
        if self.trick_lockout > 0.0 {
            self.trick_lockout = (self.trick_lockout - dt).max(0.0);
        }
        if self.trick_poise > 0.0 {
            self.trick_poise = (self.trick_poise - dt).max(0.0);
        }
        self.wobble *= (-7.0 * dt).exp();
        if self.grip {
            self.grip_time += dt;
        }
        for rail in self.rails.iter_mut().filter(|r| r.drift != 0.0) {
            rail.shift(rail.drift * dt);
        }

        match self.motion {
            MotionState::Water => self.step_water(dt),
            MotionState::Air => self.step_air(dt),
            MotionState::Rail { rail_id } => self.step_rail(dt, rail_id),
            MotionState::Skim => self.step_skim(dt),
        }

        self.step_krampus(dt);
        self.stream_rails();
        self.top_speed = self.top_speed.max(self.speed());
    }

    /// Where Krampus sits when he is `fuse` seconds away: behind and a little below, clear of
    /// the scoreboard at the top of the screen.
    fn krampus_seat(&self, fuse: f32) -> Vec2 {
        let gap = fuse.max(0.0) * KRAMPUS_METRES_PER_SECOND;
        Vec2::new(self.pos.x - gap * 0.99, (self.pos.y - gap * 0.12).max(2.5))
    }

    fn step_krampus(&mut self, dt: f32) {
        if self.motion == MotionState::Water || !self.running() {
            // He will not follow the yeti under the ice.
            self.krampus.hunting = false;
            return;
        }
        if !self.krampus.hunting {
            if self.combo_mult < KRAMPUS_WAKE_MULT {
                return;
            }
            let committed = self.time_to_sea().max(self.ride_out_time());
            let fuse = KRAMPUS_FUSE.max(committed + KRAMPUS_HEAD_START);
            self.krampus = Krampus {
                hunting: true,
                fuse,
                chase_time: 0.0,
                pos: self.krampus_seat(fuse),
            };
            self.events.push(SurfEvent::KrampusWake);
        }
        // Time crawls for him too up by the North Star.
        let dt = dt * self.clock_rate();
        self.krampus.chase_time += dt;
        self.krampus.fuse -= dt;
        let seat = self.krampus_seat(self.krampus.fuse);
        let k = &mut self.krampus;
        k.pos += (seat - k.pos) * (1.0 - (-9.0 * dt).exp());
        if k.fuse > 0.0 {
            return;
        }

        // SNATCHED: the whole pot goes in his sack and the yeti is flung at the sea.
        let lost = self.unbanked_value();
        self.krampus.hunting = false;
        self.krampus_snatches += 1;
        self.combo_pts = 0.0;
        self.combo_mult = 1.0;
        self.streak = 0;
        self.consecutive_skims = 0;
        self.jump_rails = 0;
        self.jump_skims = 0;
        self.line_style = 0.0;
        self.line_fumbles = 0;
        self.grip_live = false;
        if self.motion != MotionState::Skim {
            self.motion = MotionState::Air;
            self.vel = Vec2::new((self.vel.x * 0.6).max(10.0), self.vel.y.min(0.0) - 4.0);
            self.affix_lockout = SNATCH_LOCKOUT;
            self.wobble = 0.78;
        }
        self.events.push(SurfEvent::KrampusSnatch {
            pos: self.pos,
            lost_points: lost,
        });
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

    fn apply_soft_speed_cap(speed: f32, y: f32, dt: f32) -> f32 {
        let mut s = speed;
        let soft = soft_drag_speed(y);
        if s > soft {
            let excess = s - soft;
            s -= 0.28 * excess * dt;
        }
        s.min(MAX_SPEED)
    }

    fn step_water(&mut self, dt: f32) {
        self.water_time += dt;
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
            self.jump_tricks = 0;
            self.jump_rails = 0;
            self.jump_skims = 0;
            self.arc_tricks = 0;
            self.arc_apex_used = false;
            self.line_style = 0.0;
            self.line_fumbles = 0;
            self.flipping = false;
            self.flip_angle = 0.0;
            self.spin_time = 0.0;
            self.spin_saw_apex = false;
            self.trick_poise = 0.0;
            self.wobble = 0.0;
            self.events.push(SurfEvent::Launched { pos: self.pos, speed });
            if self.breach_flip_queued {
                self.breach_flip_queued = false;
                self.flipping = true;
                self.flip_angle = 0.0;
                self.spin_time = 0.0;
                self.spin_saw_apex = false;
                self.combo_pts += 90.0;
                self.combo_mult = (self.combo_mult + 0.10).min(MAX_COMBO_MULT);
                self.line_style += 1.4;
                self.events.push(SurfEvent::BreachFlip { pos: self.pos });
            }
        } else if self.pos.y > 0.0 {
            self.pos.y = 0.0;
        }
    }

    fn step_air(&mut self, dt: f32) {
        self.vel.y -= gravity_at(self.pos.y) * dt;
        let cap = climb_limit(self.pos.y);
        if self.vel.y > cap {
            // Too steep a climb for the high sky: it bends over into forward speed.
            let speed = self.vel.length();
            self.vel.y = cap + (self.vel.y - cap) * (-CLIMB_BLEED * dt).exp();
            self.vel.x = (speed * speed - self.vel.y * self.vel.y)
                .max(self.vel.x * self.vel.x)
                .sqrt();
        }
        let in_jet = self.zone() == Zone::JetStream;
        if in_jet && self.vel.x < JET_SPEED {
            self.vel.x = (self.vel.x + JET_TAILWIND * dt).min(JET_SPEED);
        }
        // Soft high-speed drag above SOFT_DRAG_SPEED (the Jet Stream carries the yeti instead).
        let spd = self.vel.length();
        if spd > soft_drag_speed(self.pos.y) && !in_jet {
            let new_spd = Self::apply_soft_speed_cap(spd, self.pos.y, dt);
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
            self.spin_time += dt;
            self.omega = AIR_SPIN;
            self.flip_angle += AIR_SPIN * dt;
            if self.can_claim_apex() {
                self.spin_saw_apex = true;
            }
            if self.spin_turns() > MAX_TRICK_SPINS as f32 + STICK_LATE_TOL {
                // Over-spun past 1080° without sticking: dizzy tumble + lockout!
                self.flipping = false;
                self.flip_angle = 0.0;
                self.spin_time = 0.0;
                self.spin_saw_apex = false;
                self.trick_lockout = TRICK_LOCKOUT_OVERSPIN;
                self.vel *= 0.94;
                self.wobble = (self.wobble + 0.55).clamp(-0.78, 0.78);
                self.line_fumbles += 1;
                self.heading = path + self.wobble;
                self.events.push(SurfEvent::TrickOverspin { pos: self.pos });
            } else {
                self.heading = path + self.flip_angle + self.wobble;
            }
        } else {
            let target = path + self.wobble;
            let diff = wrap_pi(target - self.heading);
            self.omega = (diff * 14.0).clamp(-SETTLE, SETTLE);
            self.heading += self.omega * dt;
        }

        self.check_landmarks();

        // A fresh press grabs the first Star Rail or wave that comes within reach.
        if self.reaching() {
            let clanked = self.try_grab();
            if self.motion != MotionState::Air {
                return;
            }
            if !clanked && self.grip_time >= REACH_WINDOW {
                self.whiff();
            }
        }

        if self.pos.y <= 0.0 && self.vel.y < 0.0 {
            self.splash();
        }
    }

    fn step_rail(&mut self, dt: f32, rail_id: u32) {
        if !self.grip && self.rail_time >= RAIL_GRACE {
            // Let go during the grace period: off it comes now.
            self.let_go_of_rail(rail_id);
            return self.step_air(dt);
        }
        let Some(rail) = self.rail_by_id(rail_id) else {
            self.motion = MotionState::Air;
            return;
        };
        let (len, tier, end_angle, charged) = (rail.len(), rail.tier as f32, rail.end_angle(), rail.charged);
        let drift = rail.drift;
        let zone = self.zone();

        // Accelerating starlight grind: faster down the dives, a touch slower up the climbs,
        // and flat out in the Jet Stream.
        let in_jet = zone == Zone::JetStream;
        let accel = 4.5 + 1.6 * tier + if in_jet { JET_RAIL_ACCEL } else { 0.0 }
            - RAIL_GRAVITY_SHARE * gravity_at(self.pos.y) * rail.angle_at(self.rail_s).sin();
        let pushed = self.rail_speed + accel * dt;
        let speed = if in_jet {
            pushed.min(MAX_SPEED)
        } else {
            Self::apply_soft_speed_cap(pushed, self.pos.y, dt)
        }
        .max(CRUISE + 2.0);
        let s = self.rail_s + speed * dt;
        let loops_done = rail.loop_marks().iter().filter(|&&m| m <= s).count() as u32;
        let (pos, angle) = (rail.point_at(s), rail.angle_at(s));

        self.rail_time += dt;
        self.rail_speed = speed;
        self.rail_s = s.min(len);
        self.pos = pos;
        self.heading = angle;
        self.vel = Vec2::from_angle(angle) * speed + Vec2::new(drift, 0.0);
        self.arc_apex = self.arc_apex.max(pos.y);
        self.line_apex = self.line_apex.max(pos.y);
        self.max_apex = self.max_apex.max(pos.y);
        let grind = if drift > 0.0 { COMET_GRIND_MULT } else { 1.0 };
        self.combo_pts += (140.0 + 40.0 * tier) * grind * dt;
        if zone == Zone::MilkyWay {
            self.combo_mult = (self.combo_mult + MILKY_MULT_PER_SECOND * dt).min(MAX_COMBO_MULT);
        }
        self.check_landmarks();

        // Every loop whips the yeti faster; Low Orbit's giant loops count double.
        let orbit = if zone == Zone::LowOrbit { 2 } else { 1 };
        while self.rail_loops < loops_done {
            self.rail_loops += 1;
            self.total_loops += 1;
            let points = RAIL_LOOP_POINTS * orbit;
            self.combo_pts += points as f32;
            self.combo_mult = (self.combo_mult + RAIL_LOOP_MULT).min(MAX_COMBO_MULT);
            self.rail_speed = (self.rail_speed + LOOP_WHIP * orbit as f32).min(MAX_SPEED);
            self.line_style += 1.5;
            self.events.push(SurfEvent::RailLoop {
                pos,
                count: self.rail_loops,
                points,
            });
        }

        if s >= len && self.rail_time < DERAIL_MIN_RIDE {
            // Caught it too late to do anything about the lip: a plain launch off the end.
            self.leave_rail(end_angle, 3.0);
            self.combo_pts += 120.0;
            self.events.push(SurfEvent::RailLaunch {
                pos: self.pos,
                super_lip: false,
                mega: false,
                speed: self.vel.length(),
                points: 120,
            });
        } else if s >= len {
            // DERAIL: held on until the rail ran out. Tumble off slower with a cooler
            // multiplier, and a Thunder Rail burns half the pot.
            let before = self.unbanked_value();
            self.rail_speed *= DERAIL_SPEED_KEEP;
            self.leave_rail(end_angle, 0.0);
            self.combo_mult = (self.combo_mult - DERAIL_MULT_LOSS).max(1.0);
            if charged {
                self.combo_pts *= 0.5;
            }
            self.kick_krampus(-KRAMPUS_DERAIL_COST);
            self.affix_lockout = DERAIL_LOCKOUT;
            self.wobble = -0.6;
            self.line_fumbles += 1;
            self.derails += 1;
            self.events.push(SurfEvent::RailDerail {
                pos: self.pos,
                zapped: if charged { before - self.unbanked_value() } else { 0 },
            });
        }
    }

    fn step_skim(&mut self, dt: f32) {
        if !self.grip && self.skim_time >= SKIM_GRACE {
            // Let go during the grace period: pop off the wave now.
            self.launch_from_skim(false);
            return self.step_air(dt);
        }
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
            self.jump_tricks = 0;
            self.arc_tricks = 0;
            self.arc_apex_used = false;
            self.line_style = 0.0;
            self.line_fumbles = 0;
            self.trick_poise = 0.0;
            self.trick_lockout = 0.0;
            self.streak = 0;
            self.flops += 1;
            self.last_entry_clean = false;

            let new_speed = (spd * 0.55).max(CRUISE * 0.80);
            self.motion = MotionState::Water;
            self.water_time = 0.0;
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
        self.water_time = 0.0;
        self.pos.y = -0.05;
        self.grip_live = false;
        self.breach_flip_queued = false;
        self.trick_poise = 0.0;
        self.trick_lockout = 0.0;
        self.arc_tricks = 0;
        self.arc_apex_used = false;

        let speed = self.vel.length();
        let path = self.vel.y.atan2(self.vel.x);

        if self.air_time < MIN_JUDGED_AIR && self.combo_pts <= 0.0 {
            self.flipping = false;
            self.flip_angle = 0.0;
            self.spin_time = 0.0;
            self.spin_saw_apex = false;
            self.line_style = 0.0;
            self.line_fumbles = 0;
            self.heading = path.clamp(-1.20, -0.82);
            self.vel = Vec2::from_angle(self.heading) * speed.max(CRUISE);
            self.events.push(SurfEvent::Hop { pos: self.pos, speed });
            if self.phase == Phase::Final {
                self.finish();
            }
            return;
        }

        let err = wrap_pi(path - self.heading).abs();
        let still_spinning = std::mem::take(&mut self.flipping);
        self.flip_angle = 0.0;
        self.spin_time = 0.0;
        self.spin_saw_apex = false;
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
        let tricks = self.jump_tricks;
        let rails = self.jump_rails;
        let skims = self.jump_skims;
        let zero_trick_dive = flips == 0 && rails == 0 && skims == 0;
        let meaningful_combo = pot_pts >= 500.0 || flips >= 1 || rails >= 1 || skims >= 1;

        let escaped = self.krampus.hunting;
        let close_shave = if entry == Entry::Clean {
            self.close_shave_bonus()
        } else {
            0.0
        };
        if escaped {
            self.krampus_escapes += 1;
            self.krampus.hunting = false;
        }

        let (new_speed, banked, lost_points, report_mult) = match entry {
            Entry::Clean => {
                self.clean_entries += 1;
                self.last_entry_clean = true;
                let boost = (2.5 + 0.45 * flips as f32).min(4.5);
                let spd_after = if zero_trick_dive {
                    (speed + boost).min(CRUISE + 2.0)
                } else {
                    (speed + boost).min(MAX_SPEED)
                };
                if meaningful_combo {
                    self.streak += 1;
                    let streak_bonus = 1.0 + 0.12 * self.streak.min(5) as f32;
                    let pts = (pot_pts * pot_mult * streak_bonus * (1.0 + close_shave)).round() as u32;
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

        // Style judge rewards craft, precision, variety, and poise — never flip-spamming.
        let variety_bonus = if tricks > 0 && (rails > 0 || skims > 0) {
            1.8
        } else {
            0.0
        };
        let style_score = if tricks == 0 && rails == 0 && skims == 0 {
            if self.air_time < 1.2 { 5.0 } else { 2.5 }
        } else {
            (1.6 + self.line_style + variety_bonus - 1.5 * self.line_fumbles as f32).clamp(0.0, 10.0)
        };

        // Reset unbanked combo on water dive; carry Clean Bank Streak momentum floor into next line.
        self.combo_pts = 0.0;
        self.combo_mult = 1.0 + 0.25 * self.streak.min(4) as f32;
        self.consecutive_skims = 0;
        self.jump_skims = 0;
        self.jump_tricks = 0;
        self.line_style = 0.0;
        self.line_fumbles = 0;

        // Smoothly duck heading into guaranteed dive band [-1.20, -0.82] rad.
        let min_duck = if self.last_entry_clean { -1.10 } else { -0.92 };
        self.heading = path.clamp(-1.20, min_duck);
        self.vel = Vec2::from_angle(self.heading) * new_speed;

        self.score += banked;
        self.jumps += 1;
        self.best_streak = self.best_streak.max(self.streak);
        self.max_apex = self.max_apex.max(self.line_apex);
        self.best_bank = self.best_bank.max(banked);

        let judges = [
            (1.5 + 2.1 * (1.0 + self.line_apex / 3.0).ln()).clamp(0.0, 10.0),
            style_score,
            match entry {
                Entry::Clean => 10.0 - 3.5 * err / CLEAN_ERR,
                Entry::Sloppy => 5.5 - 2.5 * ((err - CLEAN_ERR) / (FLOP_ERR - CLEAN_ERR)).max(0.0),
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
            escaped,
            close_shave,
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

    /// The old one-tap controls, for driving the sim by hand: button down if it is up, up if
    /// it is down.
    fn toggle(sim: &mut SurfSim) -> TapOutcome {
        sim.set_hold(!sim.grip)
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

    /// One rail of `kind` in altitude `band`, alone in the sky, with the yeti parked on its start.
    fn on_fresh_rail(kind: RailKind, band: usize) -> SurfSim {
        let mut sim = started();
        sim.rails.clear();
        let rail = sim.build_rail(band, kind, 100.0, 40.0);
        sim.motion = MotionState::Air;
        sim.pos = rail.start();
        sim.vel = Vec2::new(24.0, 0.0);
        sim.heading = 0.0;
        sim.rails.push(rail);
        assert_eq!(toggle(&mut sim), TapOutcome::Accepted);
        assert!(sim.on_rail(), "{kind:?} could not be caught at its start");
        sim.drain_events();
        sim
    }

    /// A yeti in empty sky at `altitude`, flying level at `speed`.
    fn adrift(altitude: f32, speed: f32) -> SurfSim {
        let mut sim = started();
        sim.rails.clear();
        sim.band_cursor = [f32::MAX; BANDS];
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(500.0, altitude);
        sim.vel = Vec2::new(speed, 0.0);
        sim
    }

    #[test]
    fn the_jet_stream_is_a_tailwind_and_thin_air_carries_more_speed() {
        // The same second of level flight, below the Jet Stream and inside it.
        let (mut calm, mut jet) = (adrift(150.0, 60.0), adrift(JET_STREAM.0 + 60.0, 60.0));
        assert_eq!((calm.zone(), jet.zone()), (Zone::Sky, Zone::JetStream));
        for _ in 0..120 {
            calm.step(DT);
            jet.step(DT);
        }
        assert!(
            (calm.vel.x - 60.0).abs() < 0.5,
            "calm air changed speed: {}",
            calm.vel.x
        );
        assert!(
            jet.vel.x > 60.0 + 0.9 * JET_TAILWIND,
            "tailwind only gave {}",
            jet.vel.x
        );

        // It never blows past its own speed, and a rail inside it grinds harder.
        let mut fast = adrift(JET_STREAM.0 + 80.0, JET_SPEED + 10.0);
        fast.step(DT);
        assert!(fast.vel.x <= JET_SPEED + 10.0);
        let (mut low, mut high) = (
            on_fresh_rail(RailKind::Runway, 4),
            on_fresh_rail(RailKind::Runway, BAND_JET),
        );
        for sim in [&mut low, &mut high] {
            let lift = if sim.current_rail().unwrap().tier as usize == BAND_JET {
                200.0
            } else {
                0.0
            };
            sim.rails[0].pts.iter_mut().for_each(|p| p.y += lift);
            for _ in 0..60 {
                sim.step(DT);
            }
        }
        assert!(high.rail_speed > low.rail_speed + 4.0);

        // Drag bites far later up high than down by the sea.
        assert!(soft_drag_speed(COMET_BELT_FLOOR) > soft_drag_speed(0.0) + 40.0);
        let (mut sea, mut sky) = (adrift(20.0, 130.0), adrift(COMET_BELT_FLOOR + 60.0, 130.0));
        sea.vel.y = 20.0;
        for _ in 0..60 {
            sea.step(DT);
            sky.step(DT);
        }
        assert!(sky.vel.x > sea.vel.x + 5.0, "sea {} sky {}", sea.vel.x, sky.vel.x);
    }

    #[test]
    fn low_orbit_floats_and_fall_time_knows_it() {
        let (mut heavy, mut light) = (adrift(200.0, 30.0), adrift(LOW_ORBIT_FLOOR + 60.0, 30.0));
        for _ in 0..60 {
            heavy.step(DT);
            light.step(DT);
        }
        assert!((light.vel.y / heavy.vel.y - LOW_ORBIT_GRAVITY).abs() < 0.02);

        // The predicted fall matches flying it, from every zone, going up or down.
        for (y, vy) in [
            (60.0, 0.0),
            (250.0, 70.0),
            (380.0, -20.0),
            (380.0, 40.0),
            (520.0, 25.0),
            (560.0, 90.0),
        ] {
            let mut sim = adrift(y, 4.0);
            sim.vel.y = vy;
            let predicted = sim.time_to_sea();
            let mut flown = 0.0;
            while sim.in_air() {
                sim.step(DT);
                flown += DT;
            }
            assert!(
                (predicted - flown).abs() < 0.2,
                "from {y} m at {vy} m/s: predicted {predicted:.2}, flew {flown:.2}"
            );
        }

        // Nothing leaves through the top of the sky.
        let mut rocket = adrift(COMET_BELT_FLOOR + 20.0, 20.0);
        rocket.vel.y = 150.0;
        while rocket.vel.y > 0.0 {
            rocket.step(DT);
        }
        assert!(rocket.pos.y < SKY_CEILING + 140.0, "peaked at {}", rocket.pos.y);
    }

    #[test]
    fn loops_whip_the_yeti_faster_and_orbit_loops_count_double() {
        let ride_loops = |band: usize, lift: f32| {
            let mut sim = on_fresh_rail(RailKind::DoubleLoop, band);
            sim.rails[0].pts.iter_mut().for_each(|p| p.y += lift);
            let mut whips = Vec::new();
            while sim.rail_loops < 2 {
                let before = sim.rail_speed;
                sim.step(DT);
                assert!(sim.on_rail());
                for e in sim.drain_events() {
                    if let SurfEvent::RailLoop { points, .. } = e {
                        whips.push((sim.rail_speed - before, points));
                    }
                }
            }
            whips
        };
        for (gain, points) in ride_loops(2, 0.0) {
            assert!((gain - LOOP_WHIP).abs() < 1.0, "whip {gain}");
            assert_eq!(points, RAIL_LOOP_POINTS);
        }
        for (gain, points) in ride_loops(BAND_ORBIT, LOW_ORBIT_FLOOR) {
            assert!((gain - 2.0 * LOOP_WHIP).abs() < 1.5, "orbit whip {gain}");
            assert_eq!(points, 2 * RAIL_LOOP_POINTS);
        }
    }

    #[test]
    fn comets_drift_and_sling_their_speed_onto_the_launch() {
        // The streamed Comet Belt is all comets, and nothing below it moves.
        let sim = started();
        assert!(sim.rails.iter().any(|r| r.tier as usize == BAND_COMET));
        for r in &sim.rails {
            assert_eq!(
                r.drift > 0.0,
                r.tier as usize == BAND_COMET,
                "tier {} drift {}",
                r.tier,
                r.drift
            );
        }

        let ride = |drift: f32| {
            let mut sim = on_fresh_rail(RailKind::Scoop, 3);
            sim.rails[0].drift = drift;
            let start = sim.rails[0].start();
            for _ in 0..30 {
                sim.step(DT);
            }
            // The yeti is carried along with the rail it stands on.
            let rail = sim.current_rail().unwrap();
            assert!((rail.start().x - start.x - drift * 0.25).abs() < 0.05);
            assert!(rail.point_at(sim.rail_s).distance(sim.pos) < 0.01);
            assert!(rail.min.x <= sim.pos.x && sim.pos.x <= rail.max.x);
            let pot = sim.combo_pts;
            sim.step(DT);
            let grind = sim.combo_pts - pot;
            while !sim.in_rail_tip_zone() {
                sim.step(DT);
            }
            sim.drain_events();
            toggle(&mut sim);
            let slung = sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::CometSling { speed, .. } if *speed == drift));
            (sim.vel, grind, slung)
        };
        let (fixed, fixed_grind, fixed_slung) = ride(0.0);
        let (comet, comet_grind, comet_slung) = ride(20.0);
        assert!((comet.x - fixed.x - 20.0).abs() < 0.5, "fixed {fixed} comet {comet}");
        assert!((comet.y - fixed.y).abs() < 0.5);
        assert!((comet_grind / fixed_grind - COMET_GRIND_MULT).abs() < 0.05);
        assert!(comet_slung && !fixed_slung);
    }

    #[test]
    fn the_hot_tip_stretches_with_speed_and_boosts_grow_with_altitude() {
        let mut sim = on_fresh_rail(RailKind::Runway, 2);
        let rail = sim.current_rail().unwrap().clone();
        assert_eq!(rail.tip_s_at(20.0), rail.tip_s());
        let fast = rail.tip_s_at(80.0);
        assert!((rail.len() - fast - 80.0 * TIP_MIN_SECONDS).abs() < 0.01);
        assert_eq!(rail.tip_s_at(1000.0), rail.lip_s());
        // At full tilt the stretched tip still counts as a Mega Lip.
        sim.rail_speed = 80.0;
        while sim.rail_s < fast + 1.0 {
            sim.step(DT);
        }
        assert!(sim.rail_s < rail.tip_s() && sim.in_rail_tip_zone());
        toggle(&mut sim);
        assert_eq!(sim.mega_lips, 1);

        let mega_gain = |band: usize| {
            let mut sim = on_fresh_rail(RailKind::Scoop, band);
            while !sim.in_rail_tip_zone() {
                sim.step(DT);
            }
            let before = sim.rail_speed;
            toggle(&mut sim);
            sim.speed() - before
        };
        let (low, high) = (mega_gain(0), mega_gain(4));
        assert!((low - MEGA_LIP_BOOST).abs() < 0.01, "sea-level mega gave {low}");
        assert!((high - low - 4.0 * LIP_BOOST_PER_TIER).abs() < 0.01);
    }

    #[test]
    fn every_rail_kind_is_a_smooth_ridable_curve_clear_of_the_sea() {
        for seed in 0..40u64 {
            let mut sim = SurfSim::with_seed(seed);
            for (band, &(floor, _)) in BAND_ALTITUDE.iter().enumerate() {
                for kind in RailKind::ALL {
                    let rail = sim.build_rail(band, kind, 50.0, floor);
                    let what = format!("{kind:?} band {band} seed {seed}");
                    assert!(rail.min.y >= RAIL_MIN_ALTITUDE - 1e-3, "{what} dips to {}", rail.min.y);
                    assert!(rail.lip_s() > 0.0 && rail.lip_s() < rail.len(), "{what} has no lip");
                    // The white-hot tip is a real stretch with gold in front of it.
                    let tip = rail.len() - rail.tip_s();
                    assert!(tip >= 2.0, "{what} tip is only {tip:.1} m");
                    assert!(rail.tip_s() - rail.lip_s() >= tip, "{what} has no gold before its tip");
                    let loops = match kind {
                        RailKind::Loop => 1..=1,
                        RailKind::DoubleLoop => 2..=2,
                        RailKind::Corkscrew => 3..=3,
                        RailKind::Freeform => 0..=4,
                        _ => 0..=0,
                    };
                    assert!(loops.contains(&rail.loop_marks().len()), "{what}");
                    assert_eq!(rail.loop_marks().len(), rail.loop_centres().len(), "{what}");
                    assert!(rail.loop_marks().iter().all(|&m| m < rail.lip_s()), "{what}");
                    // No kinks: neighbouring segments never turn sharply.
                    for trio in rail.points().windows(3) {
                        let turn = (trio[1] - trio[0]).angle_to(trio[2] - trio[1]).abs();
                        assert!(turn < 0.3, "{what} kinks by {turn}");
                    }
                    // Riding by arc length matches the polyline end to end.
                    assert!(rail.point_at(0.0).distance(rail.start()) < 1e-3);
                    assert!(rail.point_at(rail.len()).distance(rail.end()) < 1e-3);
                    let (s, d) = rail.nearest(rail.point_at(rail.len() * 0.4), rail.len());
                    assert!(d < 1e-2 && s <= rail.len(), "{what} nearest() missed its own point");
                }
            }
        }
    }

    #[test]
    fn rails_vary_radically_in_length_and_exit_angle() {
        let mut sim = SurfSim::new();
        // Surf far enough to stream a good sample of sky.
        sim.pos.x = 4_000.0;
        sim.stream_rails();
        let band_one: Vec<&StarRail> = sim.rails.iter().filter(|r| r.tier == 1).collect();
        assert!(band_one.len() >= 20);
        let lens: Vec<f32> = band_one.iter().map(|r| r.len()).collect();
        let exits: Vec<f32> = band_one.iter().map(|r| r.end_angle()).collect();
        let (short, long) = lens.iter().fold((f32::MAX, 0.0_f32), |(a, b), &l| (a.min(l), b.max(l)));
        let (low, high) = exits
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &e| (a.min(e), b.max(e)));
        assert!(long > short * 5.0, "one band's rails only span {short:.0}..{long:.0} m");
        assert!(low < -0.2, "no rail aims back at the sea (lowest exit {low:.2})");
        assert!(high > 1.2, "no rail fires near-vertical (steepest exit {high:.2})");
        for kind in RailKind::ALL {
            assert!(sim.rails.iter().any(|r| r.kind == kind), "{kind:?} never spawned");
        }
    }

    #[test]
    fn riding_a_double_loop_goes_upside_down_twice_and_pays_for_each() {
        let mut sim = on_fresh_rail(RailKind::DoubleLoop, 1);
        let mult_before = sim.combo_mult;
        let mut upside_down = 0;
        let mut was_inverted = false;
        let mut loops = Vec::new();
        while sim.on_rail() {
            sim.step(DT);
            if sim.in_rail_lip_zone() {
                toggle(&mut sim);
            }
            let inverted = sim.on_rail() && sim.heading.cos() < -0.9;
            if inverted && !was_inverted {
                upside_down += 1;
            }
            was_inverted = inverted;
            loops.extend(sim.drain_events().into_iter().filter_map(|e| match e {
                SurfEvent::RailLoop { count, points, .. } => Some((count, points)),
                _ => None,
            }));
        }
        assert_eq!(upside_down, 2);
        assert_eq!(loops, vec![(1, RAIL_LOOP_POINTS), (2, RAIL_LOOP_POINTS)]);
        assert_eq!(sim.total_loops, 2);
        // Two loops and the Super Lip off the end.
        assert!((sim.combo_mult - mult_before - 2.0 * RAIL_LOOP_MULT - 0.5).abs() < 1e-4);
        assert!(sim.in_air() && sim.vel.x > 0.0, "the lip must throw the yeti onward");
    }

    #[test]
    fn rail_exits_follow_the_rail() {
        // A kicker fires almost straight up off its Super Lip.
        let mut kicker = on_fresh_rail(RailKind::Kicker, 1);
        while !kicker.in_rail_lip_zone() {
            kicker.step(DT);
        }
        assert_eq!(toggle(&mut kicker), TapOutcome::Accepted);
        assert!(kicker.vel.y > kicker.vel.x * 2.0, "kicker launched at {:?}", kicker.vel);

        // A dive bomb picks up speed downhill and spits the yeti at the sea.
        let mut bomb = on_fresh_rail(RailKind::DiveBomb, 1);
        let entry_speed = bomb.rail_speed;
        while !bomb.in_rail_tip_zone() {
            bomb.step(DT);
        }
        assert_eq!(toggle(&mut bomb), TapOutcome::Accepted);
        assert!(
            bomb.vel.y < 0.0 && bomb.vel.x > 0.0,
            "dive bomb launched at {:?}",
            bomb.vel
        );
        assert!(bomb.speed() > entry_speed + 4.0);

        // Letting go on the rising side of a loop flings the yeti skyward, still drifting right.
        let mut looper = on_fresh_rail(RailKind::Loop, 1);
        while looper.heading.sin() < 0.9 {
            looper.step(DT);
            assert!(
                looper.on_rail() && !looper.in_rail_lip_zone(),
                "never found the loop's rising side"
            );
        }
        assert_eq!(toggle(&mut looper), TapOutcome::Accepted);
        assert!(
            looper.in_air() && looper.vel.y > 15.0 && looper.vel.x >= 4.0,
            "{:?}",
            looper.vel
        );
        assert_eq!(looper.total_loops, 0, "bailing out early must not pay for the loop");
    }

    /// Ride a fresh rail and let go `after` metres past the start of its gold lip.
    fn launch_past_lip(sim: &mut SurfSim, after: f32) {
        let at = sim.current_rail().expect("on a rail").lip_s() + after;
        while sim.on_rail() && sim.rail_s < at {
            sim.step(DT);
        }
        assert_eq!(toggle(sim), TapOutcome::Accepted);
    }

    #[test]
    fn the_later_the_launch_the_bigger_until_the_rail_runs_out() {
        // Early in the gold: a Super Lip.
        let mut early = on_fresh_rail(RailKind::Runway, 1);
        let (pts0, mult0) = (early.combo_pts, early.combo_mult);
        launch_past_lip(&mut early, 0.5);
        let ev = early.drain_events();
        assert!(ev.iter().any(|e| matches!(
            e,
            SurfEvent::RailLaunch {
                super_lip: true,
                mega: false,
                ..
            }
        )));
        let early_mult = early.combo_mult - mult0;

        // On the white-hot tip: a Mega Lip, worth more of everything.
        let mut late = on_fresh_rail(RailKind::Runway, 1);
        while !late.in_rail_tip_zone() {
            late.step(DT);
        }
        assert_eq!(toggle(&mut late), TapOutcome::Accepted);
        let ev = late.drain_events();
        assert!(ev.iter().any(|e| matches!(e, SurfEvent::RailLaunch { mega: true, .. })));
        assert_eq!(late.mega_lips, 1);
        assert!(late.combo_mult - mult0 > early_mult + 0.4);
        assert!(
            late.speed() > early.speed() + 3.0,
            "{} vs {}",
            late.speed(),
            early.speed()
        );
        assert!(late.combo_pts - pts0 > early.combo_pts - pts0);

        // Never: the yeti derails, slower, cooler, and briefly unable to grab anything.
        let mut never = on_fresh_rail(RailKind::Runway, 1);
        never.combo_mult = 4.0;
        while never.on_rail() {
            never.step(DT);
        }
        let ev = never.drain_events();
        assert!(ev.iter().any(|e| matches!(e, SurfEvent::RailDerail { zapped: 0, .. })));
        assert_eq!(never.derails, 1);
        assert!((never.combo_mult - (4.0 - DERAIL_MULT_LOSS)).abs() < 0.01);
        assert!(never.affix_lockout > 0.0);
        assert!(never.speed() < late.speed() - 10.0);
    }

    #[test]
    fn a_rail_caught_at_its_very_end_cannot_derail() {
        let mut sim = started();
        sim.rails.clear();
        let rail = sim.build_rail(1, RailKind::Scoop, 100.0, 40.0);
        let near_end = rail.len() - RAIL_CATCH_END_MARGIN - 1.0;
        sim.motion = MotionState::Air;
        sim.pos = rail.point_at(near_end);
        sim.vel = Vec2::new(30.0, 0.0);
        sim.rails.push(rail);
        assert_eq!(toggle(&mut sim), TapOutcome::Accepted);
        assert!(sim.on_rail());
        while sim.on_rail() {
            sim.step(DT);
        }
        assert_eq!(sim.derails, 0);
        assert!(sim.affix_lockout <= 0.0);
    }

    #[test]
    fn thunder_rails_double_the_pot_or_burn_half_of_it() {
        let charged = |sim: &mut SurfSim| {
            let id = sim.current_rail().expect("on a rail").id;
            sim.rails.iter_mut().find(|r| r.id == id).expect("rail").charged = true;
            sim.combo_pts = 4_000.0;
            sim.combo_mult = 2.0;
        };

        let mut win = on_fresh_rail(RailKind::Scoop, 2);
        charged(&mut win);
        while !win.in_rail_tip_zone() {
            win.step(DT);
        }
        let before = win.combo_pts + MEGA_LIP_POINTS as f32;
        toggle(&mut win);
        assert!((win.combo_pts - 2.0 * before).abs() < 1.0);
        assert_eq!(win.thunderclaps, 1);
        assert!(
            win.drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::Thunderclap { bonus, .. } if *bonus > 8_000))
        );

        // Bailing out on the plain gold is safe: no double, no burn.
        let mut safe = on_fresh_rail(RailKind::Scoop, 2);
        charged(&mut safe);
        launch_past_lip(&mut safe, 0.5);
        assert_eq!(safe.thunderclaps, 0);
        assert!(safe.combo_pts > 4_000.0 && safe.combo_pts < 6_000.0);

        let mut lose = on_fresh_rail(RailKind::Scoop, 2);
        charged(&mut lose);
        while lose.on_rail() {
            lose.step(DT);
        }
        let zapped = lose.drain_events().into_iter().find_map(|e| match e {
            SurfEvent::RailDerail { zapped, .. } => Some(zapped),
            _ => None,
        });
        assert!(zapped.is_some_and(|z| z > 4_000), "{zapped:?}");
        assert!(lose.combo_pts < 2_600.0, "{}", lose.combo_pts);
    }

    /// High over the sea on a hot line, with nothing to grab.
    fn hot_line_at(altitude: f32) -> SurfSim {
        let mut sim = started();
        sim.rails.clear();
        sim.band_cursor = [f32::MAX; BANDS];
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(500.0, altitude);
        sim.vel = Vec2::new(30.0, 0.0);
        sim.air_time = 1.0;
        sim.jump_rails = 3;
        sim.combo_pts = 5_000.0;
        sim.combo_mult = KRAMPUS_WAKE_MULT;
        sim
    }

    #[test]
    fn krampus_wakes_on_a_hot_multiplier_and_takes_the_pot_from_anyone_too_high() {
        // A cool line never meets him.
        let mut cool = hot_line_at(60.0);
        cool.combo_mult = KRAMPUS_WAKE_MULT - 0.5;
        cool.step(DT);
        assert!(!cool.krampus.hunting && cool.dive_margin().is_none());

        // From 60 m the sea is three seconds away: plenty of time.
        let mut low = hot_line_at(60.0);
        low.step(DT);
        assert!(low.krampus.hunting);
        assert!(low.drain_events().iter().any(|e| matches!(e, SurfEvent::KrampusWake)));
        assert!(low.dive_margin().is_some_and(|m| m > 8.0));
        let report = run_until_water(&mut low);
        assert!(report.escaped && report.points > 20_000 && report.close_shave == 0.0);
        assert!(!low.krampus.hunting);
        assert_eq!((low.krampus_escapes, low.krampus_snatches), (1, 0));

        // Up in the Comet Belt with him five seconds behind, there is no getting down in time.
        let mut high = hot_line_at(60.0);
        high.step(DT);
        high.pos.y = COMET_BELT_FLOOR + 100.0;
        high.krampus.fuse = 5.0;
        assert!(high.dive_margin().is_some_and(|m| m < 0.0));
        let mut lost = None;
        while lost.is_none() {
            high.step(DT);
            lost = high.drain_events().into_iter().find_map(|e| match e {
                SurfEvent::KrampusSnatch { lost_points, .. } => Some(lost_points),
                _ => None,
            });
        }
        assert_eq!(lost, Some(25_000));
        assert_eq!((high.unbanked_value(), high.streak, high.krampus_snatches), (0, 0, 1));
        assert!(high.in_air() && high.affix_lockout > 0.0 && !high.krampus.hunting);
        let report = run_until_water(&mut high);
        // All that is left to bank is the height of the fall.
        assert!(!report.escaped && report.points < 20_000 && report.mult == 1.0);
    }

    #[test]
    fn waking_him_at_the_top_of_a_huge_launch_still_leaves_time_to_dive() {
        let mut sim = hot_line_at(150.0);
        sim.vel = Vec2::new(20.0, 80.0);
        sim.step(DT);
        assert!(sim.krampus.hunting && sim.krampus.fuse > KRAMPUS_FUSE);
        assert!(sim.dive_margin().is_some_and(|m| m > KRAMPUS_HEAD_START - 0.5));
        assert!(run_until_water(&mut sim).escaped);
    }

    #[test]
    fn diving_in_under_his_nose_pays_a_close_shave() {
        let bank_from = |fuse: f32| {
            let mut sim = hot_line_at(20.0);
            sim.step(DT);
            sim.krampus.fuse = fuse;
            run_until_water(&mut sim)
        };
        let far = bank_from(10.0);
        let close = bank_from(2.0);
        assert_eq!(far.close_shave, 0.0);
        assert!(close.close_shave > 0.3 && close.close_shave <= CLOSE_SHAVE_BONUS);
        assert!(close.points as f32 > far.points as f32 * 1.3);
    }

    #[test]
    fn a_mega_lip_holds_krampus_up_and_a_derail_helps_him() {
        let fuse_after = |ride: fn(&mut SurfSim)| {
            let mut sim = on_fresh_rail(RailKind::Runway, 1);
            sim.combo_mult = KRAMPUS_WAKE_MULT;
            sim.step(DT);
            assert!(sim.krampus.hunting);
            sim.krampus.fuse = 6.0;
            let t0 = sim.krampus.chase_time;
            ride(&mut sim);
            // Fuse as it would stand had the clock not run during the ride.
            sim.krampus.fuse + (sim.krampus.chase_time - t0)
        };
        let mega = fuse_after(|sim| {
            while !sim.in_rail_tip_zone() {
                sim.step(DT);
            }
            toggle(sim);
        });
        let gold = fuse_after(|sim| launch_past_lip(sim, 0.5));
        let derail = fuse_after(|sim| {
            while sim.on_rail() {
                sim.step(DT);
            }
        });
        assert!((gold - 6.0).abs() < 0.05, "{gold}");
        assert!(mega > gold + 0.8, "{mega}");
        assert!(derail < gold - 0.5, "{derail}");
    }

    #[test]
    fn nothing_moves_before_start() {
        let mut sim = SurfSim::new();
        for _ in 0..300 {
            sim.trick_tap();
            toggle(&mut sim);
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
                toggle(&mut sim);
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
    fn spin_and_stick_gold_tiers_fumble_and_overspin() {
        // 1. Clean 360° Spin & Stick with hardware bounce debounce and clean entry.
        let mut sim = started();
        run_until_air(&mut sim);
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        assert!(sim.flipping);
        // Immediate hardware double-bounce within <= 0.04 s is ignored without fumbling.
        sim.step(0.02);
        assert_eq!(sim.trick_tap(), TapOutcome::Ignored);
        assert!(sim.flipping);
        // Wait until Gold Stick window (~1.0 turn) and stick it!
        while sim.trick_stick_zone().is_none() {
            sim.step(DT);
        }
        sim.drain_events();
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        assert!(!sim.flipping);
        assert!(sim.trick_poise > 0.0);
        let evs = sim.drain_events();
        assert!(
            evs.iter().any(|e| matches!(
                e,
                SurfEvent::TrickStick {
                    spins: 1,
                    stale: false,
                    ..
                }
            )),
            "expected clean 360° TrickStick event"
        );
        let r = run_until_water(&mut sim);
        assert_eq!(r.flips, 1);
        assert_eq!(r.entry, Entry::Clean, "err {}", r.err);

        // 2. Early off-gold mash triggers TrickFumble + lockout, and follow-up mash extends lockout.
        let mut sim_mash = started();
        run_until_air(&mut sim_mash);
        sim_mash.pos = Vec2::new(0.0, 50.0);
        sim_mash.vel = Vec2::new(18.0, 14.0);
        assert_eq!(sim_mash.trick_tap(), TapOutcome::Accepted);
        for _ in 0..(0.14 / DT) as usize {
            sim_mash.step(DT);
        }
        assert!(sim_mash.trick_stick_zone().is_none());
        sim_mash.drain_events();
        assert_eq!(sim_mash.trick_tap(), TapOutcome::Blocked);
        assert!(!sim_mash.flipping);
        assert!(sim_mash.trick_lockout > 0.4);
        assert!(
            sim_mash
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::TrickFumble { .. }))
        );
        let lock_before = sim_mash.trick_lockout;
        assert_eq!(sim_mash.trick_tap(), TapOutcome::Blocked);
        assert!(sim_mash.trick_lockout > lock_before);
        assert!(
            sim_mash
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::TrickLockout { .. }))
        );

        // 3. Holding nerve to 720° (2 turns) & 1080° (3 turns), and over-spinning past 3.22 turns.
        let mut sim_720 = started();
        sim_720.motion = MotionState::Air;
        sim_720.pos = Vec2::new(0.0, 90.0);
        sim_720.vel = Vec2::new(22.0, 20.0);
        sim_720.heading = sim_720.vel.y.atan2(sim_720.vel.x);
        sim_720.trick_tap();
        while !matches!(sim_720.trick_stick_zone(), Some((2, true))) {
            sim_720.step(DT);
        }
        sim_720.drain_events();
        assert_eq!(sim_720.trick_tap(), TapOutcome::Accepted);
        assert!(sim_720.drain_events().iter().any(|e| matches!(
            e,
            SurfEvent::TrickStick {
                spins: 2,
                perfect: true,
                ..
            }
        )));
        assert_eq!(sim_720.jump_flips, 2);

        let mut sim_over = started();
        sim_over.motion = MotionState::Air;
        sim_over.pos = Vec2::new(0.0, 120.0);
        sim_over.vel = Vec2::new(20.0, 30.0);
        sim_over.heading = sim_over.vel.y.atan2(sim_over.vel.x);
        sim_over.trick_tap();
        sim_over.drain_events();
        for _ in 0..(3.0 / DT) as usize {
            sim_over.step(DT);
            if !sim_over.flipping {
                break;
            }
        }
        assert!(!sim_over.flipping);
        assert!(sim_over.trick_lockout > 0.5);
        assert!(
            sim_over
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::TrickOverspin { .. }))
        );
    }

    #[test]
    fn apex_bonus_and_freshness_decay_reset_on_rail() {
        let mut sim = started();
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(0.0, 140.0);
        sim.vel = Vec2::new(20.0, 2.0); // Inside Apex Zenith window!
        sim.heading = sim.vel.y.atan2(sim.vel.x);
        sim.rails.clear();
        assert!(sim.can_claim_apex());

        // Trick 1 (Fresh + Apex): full payout + Apex bonus.
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        while !matches!(sim.trick_stick_zone(), Some((1, true))) {
            sim.step(DT);
        }
        sim.drain_events();
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        let pts_1 = sim
            .drain_events()
            .into_iter()
            .find_map(|e| match e {
                SurfEvent::TrickStick {
                    points,
                    apex: true,
                    stale: false,
                    ..
                } => Some(points),
                _ => None,
            })
            .expect("expected fresh Apex TrickStick");
        assert!(sim.arc_apex_used);
        assert_eq!(sim.arc_tricks, 1);

        // Wait out poise, do Trick 2 (repeat: diminished, no apex).
        while sim.trick_poise > 0.0 {
            sim.step(DT);
        }
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        while !matches!(sim.trick_stick_zone(), Some((1, true))) {
            sim.step(DT);
        }
        sim.drain_events();
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        let pts_2 = sim
            .drain_events()
            .into_iter()
            .find_map(|e| match e {
                SurfEvent::TrickStick {
                    points,
                    apex: false,
                    stale: false,
                    ..
                } => Some(points),
                _ => None,
            })
            .expect("expected diminished 2nd TrickStick");
        assert!(
            pts_2 < pts_1,
            "2nd trick ({pts_2}) must pay less than fresh Apex ({pts_1})"
        );

        // Trick 3 on the same arc -> STALE (20%, zero mult gain).
        while sim.trick_poise > 0.0 {
            sim.step(DT);
        }
        let mult_before_stale = sim.combo_mult;
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        while !matches!(sim.trick_stick_zone(), Some((1, true))) {
            sim.step(DT);
        }
        sim.drain_events();
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        let pts_3 = sim
            .drain_events()
            .into_iter()
            .find_map(|e| match e {
                SurfEvent::TrickStick {
                    points, stale: true, ..
                } => Some(points),
                _ => None,
            })
            .expect("expected stale 3rd TrickStick");
        assert!(pts_3 < pts_2, "3rd trick ({pts_3}) must be stale (< {pts_2})");
        assert!(
            (sim.combo_mult - mult_before_stale).abs() < 1e-5,
            "stale trick adds zero mult"
        );

        // Snapping onto a Star Rail refreshes freshness and Apex availability!
        sim.rails.push(StarRail::scoop(
            7777,
            2,
            sim.pos.x - 1.0,
            sim.pos.y,
            sim.pos.x + 25.0,
            sim.pos.y + 6.0,
            -1.8,
        ));
        assert_eq!(toggle(&mut sim), TapOutcome::Accepted);
        assert!(sim.on_rail());
        assert_eq!(sim.arc_tricks, 0, "Star Rail must refresh arc_tricks");
        assert!(!sim.arc_apex_used, "Star Rail must refresh arc_apex_used");
    }

    #[test]
    fn rail_super_lip_and_rail_pop_flip_work() {
        // Test Super Lip Launch.
        let mut sim = started();
        run_until_air(&mut sim);
        while sim.can_snap_rail_now().is_none() {
            sim.step(DT);
        }
        toggle(&mut sim);
        assert!(sim.on_rail());
        while !sim.in_rail_lip_zone() {
            sim.step(DT);
        }
        let spd_before = sim.rail_speed;
        toggle(&mut sim);
        assert!(sim.in_air());
        assert!(sim.speed() >= spd_before + 4.0);
        assert_eq!(sim.super_lips, 1);

        // Test Mid-Rail Star Pop (inside 0.38..=0.62 Star Crystal zone).
        let mut sim2 = started();
        run_until_air(&mut sim2);
        while sim2.can_snap_rail_now().is_none() {
            sim2.step(DT);
        }
        toggle(&mut sim2);
        assert!(sim2.on_rail());
        while !sim2.in_rail_star_pop_zone() {
            sim2.step(DT);
        }
        sim2.drain_events();
        sim2.trick_tap();
        assert!(sim2.in_air());
        assert!(sim2.flipping);
        assert!(sim2.vel.y >= 16.0);
        assert_eq!(sim2.rail_pops, 1);
        assert_eq!(sim2.star_pops, 1);
        assert!(sim2.drain_events().iter().any(|e| matches!(
            e,
            SurfEvent::RailPopFlip {
                star_pop: true,
                points: 300,
                ..
            }
        )));

        // Test clean early tangent Rail Launch (rail pointing upward, before the lip): no slam, no lockout.
        let mut sim3 = started();
        run_until_air(&mut sim3);
        while sim3.can_snap_rail_now().is_none() {
            sim3.step(DT);
        }
        toggle(&mut sim3);
        assert!(sim3.on_rail());
        while sim3.rail_time < RAIL_BAIL_TIME || sim3.heading.sin() < RAIL_FLING_MIN_RISE {
            sim3.step(DT);
        }
        assert!(!sim3.in_rail_lip_zone());
        let spd3 = sim3.rail_speed;
        assert_eq!(toggle(&mut sim3), TapOutcome::Accepted);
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
        toggle(&mut sim);
        assert!(sim.is_skimming());
        let mut sim_wipe = sim.clone();
        let mut sim_left = sim.clone();

        // Branch 1: Right Crest Launch gives maximum rocket speed (+14 m/s) & level exit.
        while !sim.in_skim_crest_zone() {
            sim.step(DT);
        }
        let spd = sim.speed();
        let mult_before = sim.combo_mult;
        toggle(&mut sim);
        assert!(sim.in_air());
        assert!(!sim.flipping);
        assert!(sim.speed() >= spd + 13.0);
        assert!(sim.combo_mult >= (mult_before + 0.99).min(MAX_COMBO_MULT));
        assert_eq!(sim.crest_launches, 1);

        // Branch 1b: Left Crest Spin gives moderate boost (+7 m/s) + enters Spin & Stick.
        while !sim_left.in_skim_crest_zone() {
            sim_left.step(DT);
        }
        let spd_l = sim_left.speed();
        sim_left.trick_tap();
        assert!(sim_left.in_air());
        assert!(sim_left.flipping);
        assert!(
            sim_left.speed() < spd_l + 9.0 && sim_left.speed() >= spd_l + 6.5,
            "Left Crest Spin should have distinct moderate boost vs Right Crest Launch"
        );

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
    fn a_press_that_finds_nothing_whiffs_and_pressing_in_lockout_stumbles() {
        let whiffed = |sim: &mut SurfSim| {
            let hit = sim
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::AffixWhiff { .. }));
            hit && sim.affix_lockout > 0.4 && !sim.reaching()
        };
        let mut sim = adrift(40.0, 15.0);
        sim.vel.y = 12.0;
        let mut quick = sim.clone();

        // Held: it reaches for REACH_WINDOW, then gives up.
        assert_eq!(sim.press(), TapOutcome::Accepted);
        while sim.grip_time < REACH_WINDOW - 2.0 * DT {
            sim.step(DT);
        }
        assert!(sim.reaching() && sim.affix_lockout == 0.0);
        for _ in 0..4 {
            sim.step(DT);
        }
        assert!(whiffed(&mut sim));
        // Keeping the button down after that does nothing more; nor does letting it go.
        for _ in 0..30 {
            sim.step(DT);
        }
        assert_eq!(sim.release(), TapOutcome::Ignored);
        assert!(sim.drain_events().is_empty());

        // Let go early: the same whiff, straight away.
        quick.press();
        quick.step(DT);
        assert_eq!(quick.release(), TapOutcome::Blocked);
        assert!(whiffed(&mut quick));

        // Pressing while locked out is a stumble, and that press reaches for nothing.
        let (spd, lock) = (quick.speed(), quick.affix_lockout);
        assert_eq!(quick.press(), TapOutcome::Blocked);
        assert!(quick.affix_lockout > lock);
        assert!(quick.speed() < spd * 0.96);
        assert!(!quick.reaching());

        // And a press under water does not carry into the air.
        let mut wet = started();
        assert_eq!(wet.press(), TapOutcome::Ignored);
        run_until_air(&mut wet);
        assert!(wet.grip && !wet.reaching());
    }

    #[test]
    fn breach_flip_fires_only_in_breach_window() {
        let mut sim = started();
        // Deep underwater past WATER_TRICK_GRACE: early tap whiffs & locks out (no mash absorption!).
        for _ in 0..30 {
            sim.step(DT);
        }
        assert!(sim.water_time > WATER_TRICK_GRACE);
        assert!(!sim.in_breach_window());
        sim.drain_events();
        assert_eq!(sim.trick_tap(), TapOutcome::Blocked);
        assert!(!sim.breach_flip_queued);
        assert!(sim.trick_lockout > 0.4);
        assert!(
            sim.drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::TrickWhiff { .. }))
        );

        // Fresh dive with restraint: wait cleanly for breach window, then tap once.
        let mut sim2 = started();
        while !sim2.in_breach_window() {
            sim2.step(DT);
        }
        assert_eq!(sim2.trick_tap(), TapOutcome::Accepted);
        assert!(sim2.breach_flip_queued);
        run_until_air(&mut sim2);
        assert!(sim2.flipping);
        assert!(
            sim2.drain_events()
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
        toggle(&mut sim_rail);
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
        toggle(&mut sim_skim_ok);
        assert!(sim_skim_ok.is_skimming());
        sim_skim_ok.time_left = 0.05;
        let mut sim_skim_wipe = sim_skim_ok.clone();

        while !sim_skim_ok.in_skim_crest_zone() {
            sim_skim_ok.step(DT);
        }
        assert_eq!(sim_skim_ok.phase, Phase::Final);
        toggle(&mut sim_skim_ok);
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
        sim_flop.trick_tap();
        let r_flop = run_until_water(&mut sim_flop);
        assert_eq!(sim_flop.phase, Phase::Done);
        assert_eq!(r_flop.entry, Entry::Flop);
        assert!(r_flop.lost_points > 0);
        assert_eq!(r_flop.points, 0);
        assert_eq!(sim_flop.score, score_flop_before);

        // (d) Clock expires with the button held in empty sky -> the press goes dead quietly:
        // nothing can be grabbed on the final dive, and there is no stumble for it.
        let mut sim_final_hold = adrift(40.0, 15.0);
        sim_final_hold.time_left = 0.02;
        assert_eq!(sim_final_hold.press(), TapOutcome::Accepted);
        assert!(sim_final_hold.reaching());
        for _ in 0..(0.40 / DT) as usize {
            sim_final_hold.step(DT);
        }
        assert_eq!(sim_final_hold.phase, Phase::Final);
        assert!(!sim_final_hold.reaching());
        assert_eq!(sim_final_hold.affix_lockout, 0.0);
        assert!(
            !sim_final_hold
                .drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::AffixWhiff { .. })),
            "entering Phase::Final must not turn an open reach into a whiff"
        );
        // Nor does a fresh press reach for anything.
        sim_final_hold.release();
        assert_eq!(sim_final_hold.press(), TapOutcome::Ignored);
        assert!(!sim_final_hold.reaching());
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
        sim.trick_tap();
        while sim.rail_in_capture_range().is_none() || !sim.is_mid_flip_blocked() {
            sim.step(DT);
            assert!(sim.in_air(), "failed to reach rail mid-flip");
        }
        sim.drain_events();
        assert_eq!(toggle(&mut sim), TapOutcome::Blocked);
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
        assert_eq!(toggle(&mut sim2), TapOutcome::Accepted);
        assert!(sim2.on_rail());
        // Step 0.06 s (< 0.14 s grace) and tap Trick.
        for _ in 0..7 {
            sim2.step(DT);
        }
        assert!(sim2.rail_time < RAIL_POP_GRACE);
        assert_eq!(sim2.trick_tap(), TapOutcome::Ignored);
        assert!(sim2.on_rail(), "must stay on rail during RAIL_POP_GRACE");
        assert_eq!(sim2.rail_pops, 0);

        // Advance past RAIL_POP_GRACE and tap Trick -> RailPopFlip succeeds.
        while sim2.rail_time < RAIL_POP_GRACE + 0.02 {
            sim2.step(DT);
        }
        assert_eq!(sim2.trick_tap(), TapOutcome::Accepted);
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

        assert_eq!(toggle(&mut sim), TapOutcome::Accepted);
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
        assert_eq!(toggle(&mut sim), TapOutcome::Accepted);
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
    fn a_held_button_clanks_once_when_a_rail_arrives_mid_flip() {
        let mut sim = started();
        sim.motion = MotionState::Air;
        sim.pos = Vec2::new(40.0, 20.0);
        sim.vel = Vec2::new(20.0, 2.0);
        sim.heading = sim.vel.y.atan2(sim.vel.x);
        sim.wobble = 0.0;
        sim.rails.clear();
        // A rail just ahead of capture range (it starts at `45.0`, the yeti at `40.0`).
        sim.rails.push(StarRail::scoop(9001, 1, 45.0, 20.0, 65.0, 26.0, -2.0));

        // Start a flip and advance ~0.05 s so the yeti is mid-flip blocked, still short of rail range.
        assert_eq!(sim.trick_tap(), TapOutcome::Accepted);
        for _ in 0..6 {
            sim.step(DT);
        }
        assert!(sim.is_mid_flip_blocked(), "expected mid-flip blocked before the press");
        assert!(sim.rail_in_capture_range().is_none());

        // Press just before the rail comes into range: nothing yet.
        sim.drain_events();
        assert_eq!(sim.press(), TapOutcome::Accepted);
        assert!(sim.reaching());

        let (mut clanks, mut whiffs, mut wobble_on_clank) = (0usize, 0usize, None);
        for _ in 0..(0.30 / DT) as usize {
            sim.step(DT);
            for ev in sim.drain_events() {
                match ev {
                    SurfEvent::RailClank { .. } => {
                        clanks += 1;
                        wobble_on_clank = Some(sim.wobble);
                    }
                    SurfEvent::AffixWhiff { .. } => whiffs += 1,
                    _ => {}
                }
            }
        }
        assert_eq!((clanks, whiffs), (1, 0), "expected one RailClank and no phantom whiff");
        let wob = wobble_on_clank.expect("wobble captured on clank");
        assert!(
            wob > 0.20 && wob < 0.40,
            "wobble should only be applied once (~0.30), got {wob:.3}"
        );
        assert!(sim.in_air() && sim.affix_lockout > 0.0);
        assert!(!sim.reaching(), "the press that clanked is spent");
    }

    /// A yeti flying level towards a lone rail of `kind` that starts 12 m ahead of it (0.4 s).
    fn approaching(kind: RailKind, band: usize) -> SurfSim {
        let mut sim = started();
        sim.rails.clear();
        sim.band_cursor = [f32::MAX; BANDS];
        let rail = sim.build_rail(band, kind, 100.0, 60.0);
        sim.motion = MotionState::Air;
        sim.pos = rail.start() - Vec2::new(12.0, 0.0);
        sim.vel = Vec2::new(30.0, 0.0);
        sim.heading = 0.0;
        sim.rails.push(rail);
        sim
    }

    #[test]
    fn holding_grabs_the_rail_and_grinds_until_the_button_comes_up() {
        // Pressed a fifth of a second early: it grabs on arrival, but that is no Star Lock.
        let mut lazy = approaching(RailKind::Runway, 2);
        while lazy.rails[0]
            .capture_at(lazy.arc_point(0.2), lazy.rail_capture_tol())
            .is_none()
        {
            lazy.step(DT);
        }
        assert_eq!(lazy.press(), TapOutcome::Accepted);
        while lazy.in_air() {
            lazy.step(DT);
        }
        assert!(lazy.on_rail());
        let snapped = |sim: &mut SurfSim| {
            sim.drain_events()
                .into_iter()
                .find_map(|e| match e {
                    SurfEvent::RailSnap { tight, .. } => Some(tight),
                    _ => None,
                })
                .expect("a rail snap")
        };
        assert!(!snapped(&mut lazy));

        // Pressed with the rail already in reach: grabbed at once, and a Star Lock.
        let mut timed = approaching(RailKind::Runway, 2);
        while timed.can_snap_rail_now().is_none() {
            timed.step(DT);
        }
        assert_eq!(timed.press(), TapOutcome::Accepted);
        assert!(timed.on_rail() && snapped(&mut timed));
        assert!(timed.rail_speed > lazy.rail_speed);

        // It stays on for as long as the button is down, and grinding pays by the second.
        let pot = timed.combo_pts;
        for _ in 0..(1.0 / DT) as usize {
            timed.step(DT);
        }
        assert!(timed.on_rail() && timed.combo_pts > pot + 100.0);

        // Up comes the button, off comes the yeti, the way the rail points.
        let along = timed.current_rail().unwrap().angle_at(timed.rail_s);
        assert_eq!(timed.release(), TapOutcome::Accepted);
        assert!(timed.in_air());
        assert!((timed.vel.y.atan2(timed.vel.x) - along).abs() < 0.02);
        assert_eq!(timed.affix_lockout, 0.0, "a proper ride is no bail");
    }

    #[test]
    fn one_press_grabs_one_thing() {
        // Hang on to a rail until it runs out, and keep the button down.
        let mut sim = on_fresh_rail(RailKind::Scoop, 2);
        while sim.on_rail() {
            sim.step(DT);
        }
        assert_eq!(sim.derails, 1);
        assert!(sim.grip && !sim.reaching(), "the press went with the rail");

        // Another rail right in the way, lockout long gone: the stale press sails through it.
        sim.affix_lockout = 0.0;
        let next = sim.build_rail(2, RailKind::Runway, sim.pos.x + 10.0, sim.pos.y + 4.0);
        sim.rails.push(next);
        sim.vel = Vec2::new(30.0, 6.0);
        for _ in 0..(0.5 / DT) as usize {
            sim.step(DT);
        }
        assert!(sim.in_air() && sim.total_rails == 1);

        // Let go, press again, and the same rail is there for the taking.
        sim.release();
        sim.pos = sim.rails[1].point_at(20.0);
        assert_eq!(sim.press(), TapOutcome::Accepted);
        assert!(sim.on_rail() && sim.total_rails == 2);
    }

    #[test]
    fn a_quick_tap_bails_after_the_grace_period_unless_caught_again() {
        let mut sim = approaching(RailKind::Runway, 2);
        while sim.can_snap_rail_now().is_none() {
            sim.step(DT);
        }
        sim.press();
        assert!(sim.on_rail());
        // Let go at once: nothing happens until the grace period is up.
        assert_eq!(sim.release(), TapOutcome::Ignored);
        let mut caught = sim.clone();
        while sim.on_rail() {
            sim.step(DT);
            assert!(sim.rail_time < RAIL_GRACE + 2.0 * DT, "still on at {}", sim.rail_time);
        }
        assert!(sim.rail_time >= RAIL_GRACE);
        assert!(sim.affix_lockout > 0.0, "bailing locks the next grab out");
        assert_eq!(sim.press(), TapOutcome::Blocked);

        // Pressed again inside the grace period: the ride just carries on.
        for _ in 0..10 {
            caught.step(DT);
        }
        assert_eq!(caught.press(), TapOutcome::Accepted);
        for _ in 0..(0.6 / DT) as usize {
            caught.step(DT);
        }
        assert!(caught.on_rail() && caught.total_rails == 1);
    }

    #[test]
    fn letting_go_on_the_way_down_throws_the_yeti_at_the_sea() {
        let mut sim = on_fresh_rail(RailKind::DiveBomb, 3);
        while sim.current_rail().unwrap().angle_at(sim.rail_s).sin() > -0.4 {
            sim.step(DT);
            assert!(sim.on_rail(), "the dive bomb never dived");
        }
        let speed = sim.rail_speed;
        sim.drain_events();
        assert_eq!(sim.release(), TapOutcome::Accepted);
        assert!(sim.in_air());
        assert!(sim.vel.y < -0.35 * speed, "flung at {:?}", sim.vel);
        assert!((sim.speed() - speed).abs() < 0.5, "a downward fling keeps its speed");
        assert!(
            sim.drain_events()
                .iter()
                .any(|e| matches!(e, SurfEvent::RailDrop { .. }))
        );
    }

    #[test]
    fn hanging_on_to_a_wave_too_long_wipes_out_and_letting_go_pops_off() {
        let skimming = || {
            let mut sim = adrift(4.0, 30.0);
            sim.vel.y = -20.0;
            sim.arc_apex = 40.0;
            assert_eq!(sim.press(), TapOutcome::Accepted);
            assert!(sim.is_skimming());
            sim
        };
        let mut greedy = skimming();
        greedy.combo_pts = 900.0;
        for _ in 0..(2.0 / DT) as usize {
            greedy.step(DT);
        }
        assert!(
            greedy.flops == 1 && greedy.score == 0,
            "held on to a wave and kept {}",
            greedy.score
        );

        let mut timed = skimming();
        while !timed.in_skim_crest_zone() {
            timed.step(DT);
        }
        assert_eq!(timed.release(), TapOutcome::Accepted);
        assert!(timed.in_air() && timed.crest_launches == 1);

        // A tap too quick to see pops off as soon as the wave lets it.
        let mut tapped = skimming();
        assert_eq!(tapped.release(), TapOutcome::Ignored);
        while tapped.is_skimming() {
            tapped.step(DT);
        }
        assert!(tapped.in_air() && tapped.skim_time < SKIM_GRACE + 2.0 * DT);
        assert_eq!(tapped.crest_launches, 0);
    }

    #[test]
    fn the_sky_is_stacked_in_seven_zones_and_each_new_one_is_a_landmark() {
        let floors = [
            (JET_STREAM.0, Zone::JetStream),
            (LOW_ORBIT_FLOOR, Zone::LowOrbit),
            (COMET_BELT_FLOOR, Zone::CometBelt),
            (SOLAR_STORM_FLOOR, Zone::SolarStorm),
            (MILKY_WAY_FLOOR, Zone::MilkyWay),
            (NORTH_STAR_FLOOR, Zone::NorthStar),
        ];
        assert_eq!(Zone::at(100.0), Zone::Sky);
        for (i, (floor, zone)) in floors.into_iter().enumerate() {
            assert_eq!((Zone::at(floor + 1.0), Zone::SPECIAL[i]), (zone, zone));
            let (alt, _, _) = LANDMARKS[zone.landmark().unwrap()];
            assert!(Zone::at(alt) == zone && alt < floor + 30.0);
            // Each has a band of rails of its own, starting inside it.
            let (lo, hi) = BAND_ALTITUDE[BAND_JET + i];
            assert_eq!((Zone::at(lo), Zone::at(hi)), (zone, zone));
        }
        assert!(LANDMARKS.windows(2).all(|w| w[0].0 < w[1].0 && w[0].2 < w[1].2));
        assert!(BAND_ALTITUDE[BANDS - 1].1 < SKY_CEILING);
    }

    #[test]
    fn every_rail_in_the_solar_storm_is_a_thunder_rail() {
        let mut sim = started();
        sim.pos.x = 5000.0;
        sim.stream_rails();
        let storm: Vec<_> = sim.rails.iter().filter(|r| r.tier as usize == BAND_STORM).collect();
        assert!(storm.len() >= 3 && storm.iter().all(|r| r.charged));
        assert!(sim.rails.iter().any(|r| !r.charged));
    }

    #[test]
    fn grinding_in_the_milky_way_pours_on_multiplier() {
        let ride = |band: usize, lift: f32| {
            let mut sim = on_fresh_rail(RailKind::Runway, band);
            let id = sim.current_rail().unwrap().id;
            sim.rails
                .iter_mut()
                .find(|r| r.id == id)
                .unwrap()
                .pts
                .iter_mut()
                .for_each(|p| p.y += lift);
            let mult = sim.combo_mult;
            for _ in 0..(1.0 / DT) as usize {
                sim.step(DT);
            }
            assert!(sim.on_rail());
            (sim.zone(), sim.combo_mult - mult)
        };
        assert_eq!(ride(BAND_MILKY, 0.0), (Zone::Sky, 0.0));
        let (zone, gained) = ride(BAND_MILKY, MILKY_WAY_FLOOR);
        assert_eq!(zone, Zone::MilkyWay);
        assert!((gained - MILKY_MULT_PER_SECOND).abs() < 0.02, "gained {gained}");
    }

    #[test]
    fn the_clock_crawls_by_the_north_star_and_nothing_flies_out_of_the_top() {
        let (mut low, mut high) = (adrift(500.0, 40.0), adrift(NORTH_STAR_FLOOR + 60.0, 40.0));
        for _ in 0..120 {
            low.step(DT);
            high.step(DT);
        }
        assert_eq!(high.zone(), Zone::NorthStar);
        assert!((HEAT_SECONDS - low.time_left - 1.0).abs() < 0.01);
        assert!((HEAT_SECONDS - high.time_left - NORTH_STAR_CLOCK).abs() < 0.01);

        // A kicker up there throws forward, not up and out.
        let mut sim = on_fresh_rail(RailKind::Kicker, BAND_STAR);
        let id = sim.current_rail().unwrap().id;
        sim.rails
            .iter_mut()
            .find(|r| r.id == id)
            .unwrap()
            .pts
            .iter_mut()
            .for_each(|p| p.y += NORTH_STAR_FLOOR);
        while !sim.in_rail_tip_zone() {
            sim.step(DT);
        }
        sim.release();
        assert!(sim.in_air() && sim.vel.y <= TOP_MAX_CLIMB + 0.01 && sim.vel.x > 40.0);
        let mut peak = 0.0_f32;
        for _ in 0..(8.0 / DT) as usize {
            sim.step(DT);
            peak = peak.max(sim.pos.y);
        }
        assert!(peak < SKY_CEILING + 15.0, "peaked at {peak}");
    }

    #[test]
    fn freeform_rails_are_all_different_and_go_every_which_way() {
        let mut sim = started();
        let (mut loops, mut dives, mut launches, mut dips) = (0, 0, 0, 0);
        let mut lengths = Vec::new();
        for i in 0..200 {
            let band = i % BANDS;
            let rail = sim.build_rail(band, RailKind::Freeform, 100.0, 60.0);
            lengths.push(rail.len() / BAND_SCALE[band]);
            loops += rail.loop_marks().len();
            match rail.end_angle() {
                a if a < -0.15 => dives += 1,
                a if a > 0.25 => launches += 1,
                a => panic!("a lip that goes nowhere: {a}"),
            }
            // Somewhere before the lip it heads downhill.
            let downhill = (0..40).any(|k| rail.angle_at(rail.lip_s() * k as f32 / 40.0).sin() < -0.3);
            dips += downhill as usize;
            // Never backwards for long: it ends well to the right of where it began.
            assert!(rail.end().x > rail.start().x + 8.0 * BAND_SCALE[band]);
        }
        lengths.sort_by(f32::total_cmp);
        // Over 60 seeds this ratio runs from 2.6 to 3.3.
        assert!(lengths[190] > 2.4 * lengths[10], "{} vs {}", lengths[190], lengths[10]);
        assert!(
            loops > 40 && dives > 15 && launches > 120 && dips > 80,
            "{loops} {dives} {launches} {dips}"
        );
    }
}
