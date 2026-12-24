//! Pure, deterministic 2D rigid-body siege simulation and game rules.
//!
//! No `web_sys` here: everything is natively testable. The app drives it with a fixed 120 Hz
//! [`SiegeSim::step`] (never change that rate: outcomes are chaotic across dt) and reads state and
//! [`SiegeEvent`]s back.
//!
//! Map of the public surface:
//! * aiming: [`LaunchCommand`], [`SiegeSim::fire`], [`SiegeSim::trigger_ability`],
//!   [`SiegeSim::predict_flight`] / [`SiegeSim::preview_path`] (wind-aware, same integrator as the sim),
//!   [`SiegeSim::current_wind_x`] (latched once per shot), [`SiegeSim::last_flight_path`];
//! * ammo: [`AmmoKind::spec`], [`SiegeSim::ammo_left`], [`SiegeSim::primary_projectile`];
//! * rules: [`SiegeSim::shot_summary`], [`SiegeSim::result`], [`SiegeEvent`];
//! * damage: [`SiegeSim::damage_block`] / [`SiegeSim::damage_elf`] are the only places HP changes.

use engine::sim::Rng;
use glam::Vec2;

pub use crate::ammo::{
    AMMO_KINDS, Ability, AmmoKind, AmmoSpec, BOMB_BLAST, BlastSpec, DIVE_SHATTER,
    DIVE_SHATTER_SPEED, KEG_BLAST, Loadout, SPLITTER_FRAGMENT, launch_speed,
};
use crate::forts::{BlockMaterial, BlockSpec, ElfKind, FortId, Mount};
use crate::scoring::DAMAGE_SLOTS;
pub use crate::scoring::{
    Challenge, DamageSource, KoCause, LevelResult, LevelStats, ShotSummary, star_rating,
};
use crate::scoring::{
    HELMET_POP_POINTS, UNUSED_SHOT_BONUS, hurt_points, keg_chain_points, keg_chain_tag, ko_points,
    ko_tag,
};

pub const GRAVITY: f32 = 12.4;
pub const CATAPULT_PIVOT: Vec2 = Vec2::new(-10.8, 0.95);
pub const LAUNCH_ORIGIN: Vec2 = Vec2::new(-10.2, 2.35);

/// The fixed step the app must use. Outcomes are chaotic across dt, so this is part of the rules.
pub const STEP_DT: f32 = 1.0 / 120.0;
/// Physics substeps per [`SiegeSim::step`].
pub const SUBSTEPS: usize = 3;
/// Duration of one physics substep at the fixed step rate.
pub const SUB_DT: f32 = STEP_DT / (SUBSTEPS as f32);
/// Flight paths (predicted and recorded) hold one point every this many substeps...
pub const PATH_SAMPLE_SUBSTEPS: usize = 9;
/// ...i.e. every this many seconds (1/40 s).
pub const PATH_SAMPLE_DT: f32 = SUB_DT * (PATH_SAMPLE_SUBSTEPS as f32);
const MAX_PATH_POINTS: usize = 480;

pub const SNOWBALL_RADIUS: f32 = AmmoKind::Snowball.spec().radius;
pub const SNOWBALL_MASS: f32 = AmmoKind::Snowball.spec().mass;
pub const BOMB_RADIUS: f32 = AmmoKind::OrnamentBomb.spec().radius;

/// 2D capsule rigid-body elf dimensions aligned to the 3D elf mesh (boots at y=0, head top at y=0.74).
pub const ELF_RADIUS: f32 = 0.175;
pub const ELF_COM_Y: f32 = 0.34;
pub const ELF_FOOT_LOCAL_Y: f32 = -0.165;
pub const ELF_HEAD_LOCAL_Y: f32 = 0.225;
pub const ELF_MASS: f32 = 1.35;
pub const ELF_INV_MASS: f32 = 1.0 / ELF_MASS;
pub const ELF_INERTIA: f32 = 0.056;
pub const ELF_INV_INERTIA: f32 = 1.0 / ELF_INERTIA;

pub const SCOUT_HP: f32 = 26.0;
pub const CAPTAIN_HP: f32 = 40.0;
/// A helmet pops on the first blockable hit of at least this much damage...
pub const HELMET_POP_THRESHOLD: f32 = 8.0;
/// ...and soaks up this much of it.
pub const HELMET_ABSORB: f32 = 34.0;
/// Non-lethal hits below this many HP emit no [`SiegeEvent::ElfHurt`] (and score nothing).
pub const HURT_EVENT_MIN: f32 = 2.0;
/// Projectile contacts slower than this only shove an elf; they deal no damage.
pub const MIN_ELF_HIT_SPEED: f32 = 1.5;
/// Landing slower than this never hurts.
pub const SAFE_LANDING_SPEED: f32 = 5.0;
/// Tilt (radians from upright) beyond which an elf has lost its footing and counts as lying down.
pub const ELF_LYING_ANGLE: f32 = 0.48;
/// "Knocked down = out": a living elf that has been lying (tilted past [`ELF_LYING_ANGLE`]) and
/// slow for this long is knocked out. The one exception is a captain's helmet (see
/// [`HELMET_SAVE_TIME`]).
pub const KNOCKDOWN_KO_TIME: f32 = 0.4;
/// A living elf with at least [`PIN_MIN_MASS`] of blocks resting on it for this long is crushed.
pub const PINNED_KO_TIME: f32 = 0.6;
/// A captain whose helmet is still on when he is floored loses the helmet instead and clambers
/// back up; a helmet popped by a hit likewise saves him from a knock-down for this long after.
pub const HELMET_SAVE_TIME: f32 = 3.0;
/// A saved captain who cannot get back on his feet within this long (wedged, buried) is out.
pub const GET_UP_LIMIT: f32 = 2.5;
/// An elf that comes to rest this far (m) or more below where it last stood has fallen off its
/// perch and is out, however gently the rubble let it down.
pub const PERCH_FALL_KO: f32 = 1.5;
/// Blocks lying on a downed elf must weigh at least this much in total to pin it.
pub const PIN_MIN_MASS: f32 = 2.0;
/// Fall damage is `(landing speed - FALL_DMG_BASE_SPEED) * FALL_DMG_PER_MPS` above the safe speed.
pub const FALL_DMG_BASE_SPEED: f32 = 4.4;
pub const FALL_DMG_PER_MPS: f32 = 7.5;
/// Blocks slower than this (relative closing speed) never hurt an elf.
pub const BLOCK_HIT_MIN_SPEED: f32 = 3.2;
pub const BLOCK_HIT_DMG_PER_MPS: f32 = 6.0;

/// Explosions never change a block's velocity by more than this (m/s), however light it is.
pub const MAX_BLAST_DV: f32 = 9.5;
/// Same cap for elves.
pub const MAX_BLAST_DV_ELF: f32 = 11.0;

const MAX_ACTIVE_BLOCKS: usize = 96;
const GROUND_STATIC_FRICTION: f32 = 0.68;
const GROUND_DYNAMIC_FRICTION: f32 = 0.54;
const VELOCITY_ITERATIONS: usize = 8;
const POSITION_ITERATIONS: usize = 3;
/// Exponential decay rate (1/s) of a projectile rolling along the snow (time-based, not per-substep).
const GROUND_ROLL_DECAY: f32 = 9.0;
const KEG_FUSE_TIME: f32 = 0.11;
/// Share of the inelastic impact impulse a shattering block (and so its shards) inherits; the rest
/// of the energy went into breaking it. Keeps shards from machine-gunning the next wall.
const SHATTER_SHOVE: f32 = 0.35;
const STATIC_MASS: f32 = 1.0e4;
/// A hung block lets go once its anchor has moved this far from where it was built.
const ANCHOR_SLACK: f32 = 0.22;
/// ...after this short beat.
pub const HUNG_RELEASE_DELAY: f32 = 0.3;
/// Share of a blast's damage / shove that gets through Bedrock or Fruitcake Stone cover (applies
/// to elves and to blocks alike).
pub const BLAST_COVER_DAMAGE: f32 = 0.3;
pub const BLAST_COVER_SHOVE: f32 = 0.45;

/// The shot resolves once everything has been calm for this long...
const SETTLE_QUIET_TIME: f32 = 0.5;
/// ...or nothing noteworthy (impact, break, blast, KO, anything moving at more than a crawl)
/// has happened for this long...
const SETTLE_STALL_TIME: f32 = 1.2;
/// ...(the last shot of the loadout waits longer: its resolution is final)...
const SETTLE_STALL_TIME_LAST_SHOT: f32 = 3.0;
/// ...though a stall never ends the shot while a living elf is still off its feet or in the air,
/// until this much time has passed without anything noteworthy.
const SETTLE_STALL_UNSTABLE: f32 = 4.0;
/// A projectile that has hit something and then stayed slower than [`SPENT_SPEED`] for this long
/// is spent: it stops where it is and no longer holds the shot open.
/// A fast body is "significant motion" only once it has travelled this far (m) or turned this
/// much (rad) since it last counted.
const MOTION_MIN_TRAVEL: f32 = 0.07;
/// Seconds after the last real event (impact, break, hit, knock-out, flight) for which motion
/// alone may still hold the shot open.
const MOTION_ONLY_LIMIT: f32 = 4.0;
const MOTION_MIN_TURN: f32 = 0.12;
const SPENT_TIME: f32 = 0.4;
const SPENT_SPEED: f32 = 1.5;
/// Below this speed a projectile that has already hit something no longer holds the shot open.
const HARMLESS_SPEED: f32 = 2.0;
/// Knocked-out elves only hold the shot open while tumbling faster than this.
const KO_TUMBLE_SPEED: f32 = 2.5;
/// A block slower than this (m/s and rad/s) counts as still (see `SiegeSim::is_calm`).
const STILL_SPEED: f32 = 0.2;
const STILL_SPIN: f32 = 0.3;
/// An untapped Splitter bursts on impact into a fan this wide (rad between fragments), each
/// fragment at least this fast.
const IMPACT_BURST_FAN: f32 = 0.55;
const IMPACT_BURST_MIN_SPEED: f32 = 6.5;
/// A projectile hitting a hung block (a weight on a rope, an icicle) with at least this much
/// momentum (kg·m/s) tears it loose.
const HUNG_SNAP_MOMENTUM: f32 = 7.0;
/// Support skin: an elf within this distance of a surface counts as standing on / touching it.
const ELF_SKIN: f32 = 0.006;
/// A body that goes back to sleep within this distance (m, and radians) of where it last slept
/// snaps back to exactly that pose, so harmless nudges leave the fort bit-identical.
const REST_SNAP: f32 = 0.012;
/// ...or, as a last resort, this long after launch.
const SHOT_HARD_CAP: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaunchCommand {
    pub angle_rad: f32,
    /// Normalised catapult tension in `[0, 1]` (see [`launch_speed`]).
    pub power: f32,
    pub ammo: AmmoKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiegePhase {
    Aiming,
    InFlight,
    Settling,
    Victory,
    OutOfAmmo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SiegeEvent {
    CatapultFired {
        ammo: AmmoKind,
    },
    /// The tap ability of the projectile in flight was used.
    AbilityTriggered {
        ammo: AmmoKind,
        pos: Vec2,
    },
    BlockImpact {
        pos: Vec2,
        intensity: f32,
        material: BlockMaterial,
    },
    BlockBroken {
        pos: Vec2,
        material: BlockMaterial,
        fractured: bool,
    },
    KegPrimed {
        pos: Vec2,
    },
    Explosion {
        pos: Vec2,
        radius: f32,
        keg: bool,
    },
    HelmetPopped {
        elf_id: usize,
        pos: Vec2,
    },
    ElfWobbled {
        elf_id: usize,
        pos: Vec2,
    },
    /// A living elf took `amount` damage and survived (non-lethal hit feedback: flash the elf,
    /// update its HUD pip). `hp_frac` is its remaining health in `(0, 1]`. Emitted for every
    /// discrete hit of at least [`HURT_EVENT_MIN`] after the helmet (so a hit fully soaked by a
    /// helmet only emits [`SiegeEvent::HelmetPopped`]); continuous crushing is not reported.
    /// A small [`SiegeEvent::ScorePopup`] ("OUCH!") accompanies it so a solid hit never reads "+0".
    ElfHurt {
        elf_id: usize,
        pos: Vec2,
        amount: f32,
        hp_frac: f32,
    },
    /// `combo` is this KO's 1-based index within the current shot.
    ElfKnocked {
        elf_id: usize,
        pos: Vec2,
        cause: KoCause,
        combo: u32,
    },
    /// Floating score text: KOs, combos and keg chains (block points are not popped).
    ScorePopup {
        pos: Vec2,
        pts: u32,
        tag: &'static str,
    },
    /// A new wind value was latched for the upcoming shot.
    WindChanged {
        wind_x: f32,
    },
    /// The shot finished settling (or the level ended mid-shot).
    ShotResolved {
        summary: ShotSummary,
    },
    /// Emitted the moment the last elf goes down, in any phase.
    Victory {
        result: LevelResult,
    },
    OutOfAmmo {
        result: LevelResult,
    },
}

/// The one ballistic integrator, shared by the live sim and the aim preview so they cannot diverge:
/// gravity, wind (weaker when hugging the ground) and linear drag applied to `vel` over `dt`.
#[inline]
pub fn ballistic_accelerate(vel: &mut Vec2, pos_y: f32, spec: &AmmoSpec, wind_x: f32, dt: f32) {
    vel.y -= GRAVITY * dt;
    let wind_factor = if pos_y > spec.radius + 0.15 {
        1.0
    } else {
        0.25
    };
    vel.x += wind_x * spec.wind_scale * wind_factor * dt;
    *vel *= (1.0 - spec.drag * dt).max(0.0);
}

/// One free-flight substep: [`ballistic_accelerate`] then advance the position.
#[inline]
pub fn ballistic_advance(pos: &mut Vec2, vel: &mut Vec2, spec: &AmmoSpec, wind_x: f32, dt: f32) {
    ballistic_accelerate(vel, pos.y, spec, wind_x, dt);
    *pos += *vel * dt;
}

/// Result of [`SiegeSim::predict_flight`].
#[derive(Clone, Debug, PartialEq)]
pub struct FlightPrediction {
    /// Launch origin, then one point every [`PATH_SAMPLE_DT`], then the impact point (if any).
    pub points: Vec<Vec2>,
    /// Predicted first contact with a block, an elf or the snow (`None` if it flies out of bounds).
    pub impact: Option<Vec2>,
    /// Seconds from launch to `impact` (or to leaving the world).
    pub flight_time: f32,
    /// True when the first contact is a block or an elf rather than the snow.
    pub hits_fort: bool,
}

/// Result of [`SiegeSim::predict_landing`]: what the aim UI may show about where a shot lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LandingHint {
    /// Predicted first contact (exact when `spread == 0`, otherwise snapped to a `spread` grid in x).
    pub point: Vec2,
    /// Half-width (m) of the uncertainty the UI should draw around `point`; 0 = exact.
    pub spread: f32,
    /// True when the first contact is a block or an elf rather than the snow.
    pub hits_fort: bool,
    /// Seconds from launch to the contact.
    pub flight_time: f32,
}

/// One highlighted gimmick block (see [`SiegeSim::gimmick_targets`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GimmickTarget {
    /// Index into [`SiegeSim::blocks`].
    pub block: usize,
    /// Centre of the block.
    pub pos: Vec2,
    /// Half-size of its axis-aligned bounding box.
    pub half_extents: Vec2,
}

/// Result of [`SiegeSim::predict_dive_landing`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiveLanding {
    /// First contact of the dive if it were triggered this instant.
    pub point: Vec2,
    /// True when that contact is a block or an elf rather than the snow.
    pub hits_fort: bool,
    /// Seconds from the tap to the contact.
    pub time_to_impact: f32,
}

/// Velocity after a Dive tap: `angle_rad` below the horizon, keeping the horizontal heading, at
/// least `min_speed`. Shared by the live ability and [`SiegeSim::predict_dive_landing`].
#[inline]
pub fn dive_velocity(vel: Vec2, angle_rad: f32, min_speed: f32) -> Vec2 {
    let sign = if vel.x < 0.0 { -1.0 } else { 1.0 };
    Vec2::new(angle_rad.cos() * sign, -angle_rad.sin()) * vel.length().max(min_speed)
}

#[derive(Clone, Debug)]
pub struct Projectile {
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub radius: f32,
    pub base_radius: f32,
    pub mass: f32,
    pub base_mass: f32,
    pub inv_mass: f32,
    pub inv_inertia: f32,
    pub ammo: AmmoKind,
    /// True for the small balls produced by the Splitter's ability.
    pub is_fragment: bool,
    /// False once it exploded or left the world (no longer simulated or drawn).
    pub active: bool,
    /// True after the first contact with anything.
    pub impacted: bool,
    /// True once it has come to rest on the snow (still drawn until the shot resolves).
    pub resting: bool,
    /// The tap ability is spent (or not available, for fragments).
    pub ability_used: bool,
    pub age: f32,
    pierce_left: u8,
    /// An untapped Splitter has just hit something: it bursts into its fragments this step.
    burst_pending: bool,
    /// A dived Icicle: shatters (a small burst) where its dive ends.
    dived: bool,
    rest_timer: f32,
    /// (elf id, seconds left) — once-per-contact damage guard.
    recent_elf_hits: Vec<(usize, f32)>,
}

impl Projectile {
    fn with_spec(spec: &'static AmmoSpec, is_fragment: bool, pos: Vec2, vel: Vec2) -> Self {
        let inertia = 0.5 * spec.mass * spec.radius * spec.radius;
        Self {
            pos,
            vel,
            angle: 0.0,
            ang_vel: 0.0,
            radius: spec.radius,
            base_radius: spec.radius,
            mass: spec.mass,
            base_mass: spec.mass,
            inv_mass: 1.0 / spec.mass,
            inv_inertia: 1.0 / inertia.max(0.02),
            ammo: spec.kind,
            is_fragment,
            active: true,
            impacted: false,
            resting: false,
            ability_used: is_fragment,
            age: 0.0,
            pierce_left: spec.max_pierce,
            burst_pending: false,
            dived: false,
            rest_timer: 0.0,
            recent_elf_hits: Vec::new(),
        }
    }

    /// A fresh projectile leaving the catapult.
    pub fn from_launch(cmd: LaunchCommand) -> Self {
        let power = cmd.power.clamp(0.0, 1.0);
        let dir = Vec2::new(cmd.angle_rad.cos(), cmd.angle_rad.sin());
        let mut p = Self::with_spec(
            cmd.ammo.spec(),
            false,
            LAUNCH_ORIGIN,
            dir * launch_speed(power),
        );
        p.ang_vel = -4.8 - power * 5.6;
        p
    }

    /// The tuning table row governing this projectile (fragments have their own).
    pub fn spec(&self) -> &'static AmmoSpec {
        if self.is_fragment {
            &SPLITTER_FRAGMENT
        } else {
            self.ammo.spec()
        }
    }

    /// Whether a tap would do something right now (in flight, before the first contact, unused).
    pub fn can_use_ability(&self) -> bool {
        self.active && !self.impacted && !self.ability_used
    }

    /// Snow-based ammo sheds a puff of snow on heavy hard impacts (retaining at least 55% mass).
    fn shed_snow(&mut self, impact_speed: f32) {
        if !matches!(self.ammo, AmmoKind::Snowball | AmmoKind::Splitter) || impact_speed < 4.5 {
            return;
        }
        let loss = ((impact_speed - 4.0) * 0.022).clamp(0.0, 0.14);
        let new_mass = (self.mass * (1.0 - loss)).max(self.base_mass * 0.55);
        self.mass = new_mass;
        self.inv_mass = 1.0 / new_mass;
        let ratio = (new_mass / self.base_mass).cbrt();
        self.radius = self.base_radius * ratio;
        let inertia = 0.5 * self.mass * self.radius * self.radius;
        self.inv_inertia = 1.0 / inertia.max(0.02);
    }
}

#[derive(Clone, Debug)]
pub struct BlockBody {
    pub id: usize,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub half: Vec2,
    pub material: BlockMaterial,
    pub mass: f32,
    pub inv_mass: f32,
    pub inv_inertia: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub destroyed: bool,
    pub awake: bool,
    pub sleep_timer: f32,
    pub is_shard: bool,
    /// Brief invulnerability window for freshly fractured shards so the creating impact sends them flying.
    pub fracture_grace: f32,
    /// When an Ornament Keg is triggered, it sizzles briefly before exploding for dramatic chain reactions!
    pub fuse_timer: Option<f32>,
    /// Frozen in place (see [`Mount`]): infinite effective mass, never woken, but (unless Bedrock)
    /// still damageable. Cleared by [`SiegeSim`] when the block's anchor is lost.
    pub pinned: bool,
    /// Index of the block this one hangs from, and where that anchor was when the fort loaded.
    pub hung_from: Option<(usize, Vec2)>,
    /// Pose in which it last slept (see `REST_SNAP`).
    rest_pose: (Vec2, f32),
    /// Seconds until a hung block whose anchor has gone lets go (`None`: still held).
    release_in: Option<f32>,
    /// Part of the fort's highlighted gimmick (see [`SiegeSim::gimmick_targets`]).
    pub gimmick: bool,
    /// Where it stood when the fort was built.
    home: Vec2,
    /// Pose at its last significant movement (see `SiegeSim::significant_motion`).
    motion_ref: (Vec2, f32),
}

impl BlockBody {
    pub fn from_spec(id: usize, spec: BlockSpec) -> Self {
        let props = spec.material.props();
        let area = (spec.w * spec.h).max(0.12);
        let is_static = spec.material.is_static();
        let mass = if is_static {
            STATIC_MASS
        } else {
            (area * props.density).clamp(0.45, 11.0)
        };
        let pinned = !is_static && spec.mount != Mount::Free;
        let frozen = is_static || pinned;
        let inertia = mass * (spec.w * spec.w + spec.h * spec.h) / 12.0;
        // Scale HP gently with cross-section so stout piers survive more than thin slats
        let area_scale = area.sqrt().clamp(0.75, 1.38);
        let hp = props.base_hp * area_scale * spec.hp_scale.max(0.01);
        Self {
            id,
            pos: Vec2::new(spec.x, spec.y),
            vel: Vec2::ZERO,
            angle: spec.angle,
            ang_vel: 0.0,
            half: Vec2::new(spec.w * 0.5, spec.h * 0.5),
            material: spec.material,
            mass,
            inv_mass: if frozen { 0.0 } else { 1.0 / mass },
            inv_inertia: if frozen { 0.0 } else { 1.0 / inertia.max(0.02) },
            hp,
            max_hp: hp,
            destroyed: false,
            awake: false,
            sleep_timer: 0.0,
            is_shard: false,
            fracture_grace: 0.0,
            fuse_timer: None,
            pinned,
            // The anchor's home position is filled in by `SiegeSim::load_fort`.
            hung_from: match spec.mount {
                Mount::HungFrom(anchor) if pinned => Some((anchor, Vec2::ZERO)),
                _ => None,
            },
            rest_pose: (Vec2::new(spec.x, spec.y), spec.angle),
            release_in: None,
            gimmick: spec.gimmick,
            home: Vec2::new(spec.x, spec.y),
            motion_ref: (Vec2::new(spec.x, spec.y), spec.angle),
        }
    }

    /// Fall asleep; if it has barely moved since it last slept, return to exactly that pose.
    fn go_to_sleep(&mut self) {
        self.vel = Vec2::ZERO;
        self.ang_vel = 0.0;
        self.awake = false;
        self.settle_pose();
    }

    fn settle_pose(&mut self) {
        let (rp, ra) = self.rest_pose;
        if self.pos.distance_squared(rp) < REST_SNAP * REST_SNAP
            && (self.angle - ra).abs() < REST_SNAP
        {
            self.pos = rp;
            self.angle = ra;
        } else {
            self.rest_pose = (self.pos, self.angle);
        }
    }

    /// Let go of a pinned block: from now on it is an ordinary rigid body.
    fn release(&mut self) {
        if !self.pinned {
            return;
        }
        self.pinned = false;
        self.hung_from = None;
        let (w, h) = (self.half.x * 2.0, self.half.y * 2.0);
        let inertia = self.mass * (w * w + h * h) / 12.0;
        self.inv_mass = 1.0 / self.mass;
        self.inv_inertia = 1.0 / inertia.max(0.02);
        self.wake();
    }

    /// Static terrain (Bedrock): infinite mass, never integrated, never woken, never damaged.
    #[inline]
    pub fn is_static(&self) -> bool {
        self.material.is_static()
    }

    /// Static terrain or a pinned block: takes part in contacts with infinite mass, never moves.
    #[inline]
    pub fn is_frozen(&self) -> bool {
        self.pinned || self.material.is_static()
    }

    /// Wake the body for simulation (no-op for static terrain and destroyed blocks).
    #[inline]
    pub fn wake(&mut self) {
        if !self.destroyed && !self.material.is_static() && !self.pinned {
            self.awake = true;
            self.sleep_timer = 0.0;
        }
    }

    /// Slow enough to be put to sleep when the shot resolves.
    fn is_still(&self) -> bool {
        self.vel.length_squared() < STILL_SPEED * STILL_SPEED && self.ang_vel.abs() < STILL_SPIN
    }

    fn is_moving(&self) -> bool {
        // Resting stacks jitter at ~0.1 m/s (un-warm-started solver), so "moving" starts well above that.
        self.awake && (self.vel.length_squared() > 0.3 * 0.3 || self.ang_vel.abs() > 0.35)
    }

    fn axes(&self) -> (Vec2, Vec2) {
        let (s, c) = self.angle.sin_cos();
        (Vec2::new(c, s), Vec2::new(-s, c))
    }

    fn world_corners(&self) -> [Vec2; 4] {
        let (ax, ay) = self.axes();
        let ex = ax * self.half.x;
        let ey = ay * self.half.y;
        [
            self.pos - ex - ey,
            self.pos + ex - ey,
            self.pos + ex + ey,
            self.pos - ex + ey,
        ]
    }

    fn aabb(&self) -> (Vec2, Vec2) {
        let (ax, ay) = self.axes();
        let rx = ax.x.abs() * self.half.x + ay.x.abs() * self.half.y;
        let ry = ax.y.abs() * self.half.x + ay.y.abs() * self.half.y;
        (
            Vec2::new(self.pos.x - rx, self.pos.y - ry),
            Vec2::new(self.pos.x + rx, self.pos.y + ry),
        )
    }

    /// Closest point of the box (surface or interior) to `p`.
    fn closest_point(&self, p: Vec2) -> Vec2 {
        let (ax, ay) = self.axes();
        let rel = p - self.pos;
        self.pos
            + ax * rel.dot(ax).clamp(-self.half.x, self.half.x)
            + ay * rel.dot(ay).clamp(-self.half.y, self.half.y)
    }

    fn velocity_at(&self, pt: Vec2) -> Vec2 {
        let r = pt - self.pos;
        self.vel + Vec2::new(-self.ang_vel * r.y, self.ang_vel * r.x)
    }

    fn apply_impulse(&mut self, j: Vec2, pt: Vec2) {
        let r = pt - self.pos;
        self.vel += j * self.inv_mass;
        self.ang_vel += cross2(r, j) * self.inv_inertia;
    }

    pub fn damage_ratio(&self) -> f32 {
        (1.0 - (self.hp / self.max_hp).clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug)]
pub struct ElfTarget {
    pub id: usize,
    pub name: &'static str,
    pub archetype: u8,
    pub kind: ElfKind,
    pub helmet_intact: bool,
    pub hp: f32,
    pub max_hp: f32,
    pub home_pos: Vec2,
    /// World center-of-mass position (when upright on y=0, `pos.y == ELF_COM_Y`).
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub radius: f32,
    pub knocked: bool,
    /// Why it was knocked out (set together with `knocked`).
    pub ko_cause: Option<KoCause>,
    pub awake: bool,
    pub grounded: bool,
    /// A block is pressing down on it this substep.
    pub pinned: bool,
    pub sleep_timer: f32,
    pub wobbled_notified: bool,
    pub ko_time: f32,
    pub idle_phase: f32,
    /// Seconds a living elf has been lying down (drives getting back up).
    pub down_timer: f32,
    pub pinned_timer: f32,
    /// A helmet-saved captain is clambering back to his feet.
    pub getting_up: bool,
    /// Seconds left of the grace a just-popped helmet gives against a knock-down.
    pub helmet_save: f32,
    /// Height (centre y) at which it last stood at rest (see [`PERCH_FALL_KO`]).
    pub perch_y: f32,
    /// Pose at its last significant movement (see `SiegeSim::significant_motion`).
    motion_ref: (Vec2, f32),
    rest_pose: (Vec2, f32),
    /// Per-`DamageSource` cooldowns.
    dmg_cooldown: [f32; DAMAGE_SLOTS],
    /// Most recent damage source and how long ago.
    last_hit: Option<(DamageSource, f32)>,
}

impl ElfTarget {
    /// A fresh, sleeping elf standing with its boots at `feet`.
    pub fn spawn(
        id: usize,
        name: &'static str,
        archetype: u8,
        kind: ElfKind,
        feet: Vec2,
        idle_phase: f32,
    ) -> Self {
        let p = feet + Vec2::new(0.0, ELF_COM_Y);
        let (hp, helmet) = match kind {
            ElfKind::Scout => (SCOUT_HP, false),
            ElfKind::ArmoredCaptain => (CAPTAIN_HP, true),
        };
        Self {
            id,
            name,
            archetype,
            kind,
            helmet_intact: helmet,
            hp,
            max_hp: hp,
            home_pos: p,
            pos: p,
            vel: Vec2::ZERO,
            angle: 0.0,
            ang_vel: 0.0,
            radius: ELF_RADIUS,
            knocked: false,
            ko_cause: None,
            awake: false,
            grounded: true,
            pinned: false,
            sleep_timer: 0.0,
            wobbled_notified: false,
            ko_time: 0.0,
            idle_phase,
            down_timer: 0.0,
            pinned_timer: 0.0,
            getting_up: false,
            helmet_save: 0.0,
            perch_y: p.y,
            motion_ref: (p, 0.0),
            rest_pose: (p, 0.0),
            dmg_cooldown: [0.0; DAMAGE_SLOTS],
            last_hit: None,
        }
    }

    #[inline]
    pub fn wake(&mut self) {
        self.awake = true;
        self.sleep_timer = 0.0;
    }

    /// Fall asleep; if it has barely moved since it last slept, return to exactly that pose.
    fn go_to_sleep(&mut self) {
        self.vel = Vec2::ZERO;
        self.ang_vel = 0.0;
        self.awake = false;
        let (rp, ra) = self.rest_pose;
        if self.pos.distance_squared(rp) < (REST_SNAP * 3.0) * (REST_SNAP * 3.0)
            && (self.angle - ra).abs() < REST_SNAP
        {
            self.pos = rp;
            self.angle = ra;
        } else {
            self.rest_pose = (self.pos, self.angle);
        }
    }

    #[inline]
    pub fn up_axis(&self) -> Vec2 {
        let (s, c) = self.angle.sin_cos();
        Vec2::new(-s, c)
    }

    /// World centers of the lower (boots/hips) and upper (chest/head) capsule spheres.
    #[inline]
    pub fn capsule_endpoints(&self) -> (Vec2, Vec2) {
        let up = self.up_axis();
        (
            self.pos + up * ELF_FOOT_LOCAL_Y,
            self.pos + up * ELF_HEAD_LOCAL_Y,
        )
    }

    /// Approximate world position above the elf's hat for 3D-projected speech bubbles.
    #[inline]
    pub fn head_world_pos(&self) -> Vec2 {
        self.pos + self.up_axis() * 0.54
    }

    #[inline]
    pub fn velocity_at(&self, pt: Vec2) -> Vec2 {
        let r = pt - self.pos;
        self.vel + Vec2::new(-self.ang_vel * r.y, self.ang_vel * r.x)
    }

    #[inline]
    pub fn apply_impulse(&mut self, j: Vec2, pt: Vec2) {
        let r = pt - self.pos;
        self.vel += j * ELF_INV_MASS;
        self.ang_vel = (self.ang_vel + cross2(r, j) * ELF_INV_INERTIA).clamp(-16.0, 16.0);
    }

    /// Remaining health in `[0, 1]` (0 once knocked out).
    #[inline]
    pub fn hp_frac(&self) -> f32 {
        if self.knocked {
            0.0
        } else {
            (self.hp / self.max_hp).clamp(0.0, 1.0)
        }
    }

    /// Coarse pose for the HUD: knocked out, alive but off its feet, or standing.
    pub fn stance(&self) -> ElfStance {
        if self.knocked {
            ElfStance::KnockedOut
        } else if wrap_pi(self.angle).abs() > ELF_LYING_ANGLE {
            ElfStance::Down
        } else {
            ElfStance::Standing
        }
    }

    /// Health, helmet and pose in one value for the HUD elf roster.
    pub fn condition(&self) -> ElfCondition {
        ElfCondition {
            hp_frac: self.hp_frac(),
            helmet: match self.kind {
                ElfKind::Scout => None,
                ElfKind::ArmoredCaptain => Some(self.helmet_intact),
            },
            stance: self.stance(),
        }
    }

    fn capsule_aabb(&self, margin: f32) -> (Vec2, Vec2) {
        let (a, b) = self.capsule_endpoints();
        let r = Vec2::splat(self.radius + margin);
        (a.min(b) - r, a.max(b) + r)
    }
}

/// Coarse pose of an elf for the HUD (see [`ElfTarget::stance`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElfStance {
    /// Alive and on its feet (or merely wobbling).
    Standing,
    /// Alive but knocked off its feet / tumbling (it may yet be knocked out, or get up).
    Down,
    /// Knocked out: counts towards victory.
    KnockedOut,
}

/// Everything the HUD needs to draw one elf's status pip (see [`ElfTarget::condition`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElfCondition {
    /// Remaining health in `[0, 1]` (0 when knocked out).
    pub hp_frac: f32,
    /// `None` for elves that never wear a helmet (scouts); `Some(true)` while a captain's helmet
    /// is still on (it soaks one solid hit), `Some(false)` once it has been popped.
    pub helmet: Option<bool>,
    pub stance: ElfStance,
}

#[derive(Clone, Copy)]
struct GroundContact {
    body: usize,
    point: Vec2,
    pen: f32,
    jn_acc: f32,
    jt_acc: f32,
    restitution: f32,
    mu_s: f32,
    mu_d: f32,
    init_vn: f32,
}

#[derive(Clone, Copy)]
struct PairContact {
    a: usize,
    b: usize,
    normal: Vec2,
    point: Vec2,
    pen: f32,
    jn_acc: f32,
    jt_acc: f32,
    restitution: f32,
    mu_s: f32,
    mu_d: f32,
    init_vn: f32,
}

#[derive(Clone, Copy, Debug)]
struct PendingBlast {
    pos: Vec2,
    spec: BlastSpec,
    keg: bool,
}

#[derive(Clone, Debug)]
pub struct SiegeSim {
    pub fort: FortId,
    pub phase: SiegePhase,
    pub blocks: Vec<BlockBody>,
    pub elves: Vec<ElfTarget>,
    /// Everything launched by the current shot (one entry, or three after a Split). Cleared when
    /// the shot resolves. Use [`SiegeSim::primary_projectile`] for camera/chatter.
    pub projectiles: Vec<Projectile>,
    /// Remaining ammunition per kind.
    pub ammo_left: Loadout,
    pub shots_fired: u32,
    pub score: u32,
    pub elapsed: f32,
    pub catapult_arm_anim: f32,
    pub fort_min_x: f32,
    pub fort_max_x: f32,
    pub fort_max_y: f32,
    pub last_shot: Option<LaunchCommand>,
    /// Most recent point of interest (first contact, then any explosion) — camera focus.
    pub last_impact_pos: Option<Vec2>,
    /// Where the current/last shot first touched anything (landing marker).
    pub first_impact_pos: Option<Vec2>,
    /// The real flown path of the current/last shot: launch origin then one point every
    /// [`PATH_SAMPLE_DT`] while the primary projectile is moving. Kept until the next `fire`.
    pub last_flight_path: Vec<Vec2>,
    /// Per-attempt statistics (challenges, results).
    pub stats: LevelStats,
    /// Summary of the previous fully resolved shot.
    pub last_shot_summary: Option<ShotSummary>,
    /// Set on victory or defeat.
    pub result: Option<LevelResult>,
    seed: u64,
    wind_x: f32,
    shot: ShotSummary,
    shot_open: bool,
    next_block_id: usize,
    quiet_timer: f32,
    shot_timer: f32,
    activity_timer: f32,
    path_tick: usize,
    pending_blasts: Vec<PendingBlast>,
    events: Vec<SiegeEvent>,
    rng: Rng,
    /// The world is frozen between shots (see [`SiegeSim::world_held`]).
    hold: bool,
    /// Seconds since the last real event of the shot (see `MOTION_ONLY_LIMIT`).
    event_timer: f32,
}

/// SplitMix64 finaliser: a full-avalanche 64-bit mixer (consecutive inputs give independent outputs).
fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn mix_seed(seed: u64, a: u64, b: u64) -> u64 {
    seed ^ (a.wrapping_add(1)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b.wrapping_add(1)).wrapping_mul(0xD1B5_4A32_D192_ED03)
}

impl SiegeSim {
    pub fn new(seed: u64) -> Self {
        let mut sim = Self {
            fort: FortId::GingerbreadGate,
            phase: SiegePhase::Aiming,
            blocks: Vec::new(),
            elves: Vec::new(),
            projectiles: Vec::new(),
            ammo_left: Loadout::default(),
            shots_fired: 0,
            score: 0,
            elapsed: 0.0,
            catapult_arm_anim: 0.0,
            fort_min_x: 3.5,
            fort_max_x: 11.5,
            fort_max_y: 6.4,
            last_shot: None,
            last_impact_pos: None,
            first_impact_pos: None,
            last_flight_path: Vec::new(),
            stats: LevelStats::default(),
            last_shot_summary: None,
            result: None,
            seed,
            wind_x: 0.0,
            shot: ShotSummary::default(),
            shot_open: false,
            next_block_id: 0,
            quiet_timer: 0.0,
            shot_timer: 0.0,
            activity_timer: 0.0,
            path_tick: 0,
            pending_blasts: Vec::new(),
            events: Vec::new(),
            rng: Rng::new(seed),
            hold: false,
            event_timer: 0.0,
        };
        sim.load_fort(FortId::GingerbreadGate);
        sim
    }

    /// (Re)load a fort. Fully reproducible: the same seed and fort always yield the same state,
    /// the same wind sequence and the same outcomes for the same inputs.
    pub fn load_fort(&mut self, fort: FortId) {
        let def = fort.def();
        self.fort = fort;
        self.phase = SiegePhase::Aiming;
        self.projectiles.clear();
        self.ammo_left = def.loadout;
        self.shots_fired = 0;
        self.score = 0;
        self.elapsed = 0.0;
        self.quiet_timer = 0.0;
        self.shot_timer = 0.0;
        self.activity_timer = 0.0;
        self.event_timer = 0.0;
        self.path_tick = 0;
        self.catapult_arm_anim = 0.0;
        self.last_shot = None;
        self.last_impact_pos = None;
        self.first_impact_pos = None;
        self.last_flight_path.clear();
        self.stats = LevelStats::default();
        self.last_shot_summary = None;
        self.result = None;
        self.shot = ShotSummary::default();
        self.shot_open = false;
        self.pending_blasts.clear();
        self.events.clear();
        self.hold = false;
        self.rng = Rng::new(mix_seed(self.seed, fort.index() as u64, 0x5EED));

        let bp = fort.blueprint();
        let (min_x, max_x, max_y) = bp.bounds();
        self.fort_min_x = min_x;
        self.fort_max_x = max_x;
        self.fort_max_y = max_y;

        self.blocks = bp
            .blocks
            .into_iter()
            .enumerate()
            .map(|(i, spec)| BlockBody::from_spec(i, spec))
            .collect();
        self.next_block_id = self.blocks.len();
        for i in 0..self.blocks.len() {
            if let Some((anchor, _)) = self.blocks[i].hung_from {
                let home = self.blocks[anchor].pos;
                self.blocks[i].hung_from = Some((anchor, home));
            }
        }

        self.elves = bp
            .elves
            .into_iter()
            .enumerate()
            .map(|(i, spawn)| {
                ElfTarget::spawn(
                    i,
                    spawn.name,
                    spawn.archetype,
                    spawn.kind,
                    Vec2::new(spawn.x, spawn.y),
                    self.rng.range_f32(0.0, std::f32::consts::TAU),
                )
            })
            .collect();

        // The first wind of the attempt is announced like every later one.
        self.latch_wind();
    }

    /// The wind for shot number `shot_index` (0-based) of `fort` under `seed`. Pure.
    ///
    /// Forts with [`FortDef::wind_per_shot`](crate::forts::FortDef) `== false` have one wind for
    /// the whole attempt (so the last shot's ghost trail stays a valid reference); the others draw
    /// an independent, uniformly distributed value from the fort's range for every shot.
    pub fn wind_for_shot(seed: u64, fort: FortId, shot_index: u32) -> f32 {
        let def = fort.def();
        if (def.wind_max - def.wind_min).abs() < 1e-6 {
            return def.wind_min;
        }
        let idx = if def.wind_per_shot {
            shot_index as u64
        } else {
            0
        };
        let h = splitmix64(
            splitmix64(seed ^ splitmix64(fort.index() as u64 + 1)) ^ (idx + 0x57_494E_44),
        );
        // 24 high bits -> uniform in [0, 1).
        let u = (h >> 40) as f32 / (1u64 << 24) as f32;
        def.wind_min + u * (def.wind_max - def.wind_min)
    }

    fn latch_wind(&mut self) {
        self.wind_x = Self::wind_for_shot(self.seed, self.fort, self.shots_fired);
        self.events.push(SiegeEvent::WindChanged {
            wind_x: self.wind_x,
        });
    }

    pub fn fort_center_x(&self) -> f32 {
        0.5 * (self.fort_min_x + self.fort_max_x)
    }

    pub fn fort_distance(&self) -> f32 {
        (self.fort_center_x() - LAUNCH_ORIGIN.x).max(1.0)
    }

    /// Horizontal wind acceleration (m/s²) for the current shot. Latched when aiming begins and
    /// constant until the shot has resolved; negative = headwind.
    pub fn current_wind_x(&self) -> f32 {
        self.wind_x
    }

    pub fn remaining_elves(&self) -> usize {
        self.elves.iter().filter(|e| !e.knocked).count()
    }

    /// Total shots left across all ammo kinds.
    pub fn shots_left(&self) -> u32 {
        self.ammo_left.total()
    }

    pub fn ammo_count(&self, kind: AmmoKind) -> u8 {
        self.ammo_left.count(kind)
    }

    /// The projectile the camera and chatter should follow: the first one still active
    /// (after a Split that is the middle fragment).
    pub fn primary_projectile(&self) -> Option<&Projectile> {
        self.projectiles.iter().find(|p| p.active)
    }

    /// Whether a tap right now would trigger the in-flight ability.
    pub fn ability_ready(&self) -> bool {
        self.phase == SiegePhase::InFlight && self.projectiles.iter().any(|p| p.can_use_ability())
    }

    /// Live summary of the shot in progress (or of the last one, until the next `fire`).
    pub fn shot_summary(&self) -> ShotSummary {
        self.shot
    }

    pub fn drain_events(&mut self) -> Vec<SiegeEvent> {
        std::mem::take(&mut self.events)
    }

    /// Wake every block and elf (useful for testing structural stacking stability).
    pub fn wake_all(&mut self) {
        for b in &mut self.blocks {
            b.wake();
        }
        for e in &mut self.elves {
            e.wake();
        }
    }

    /// True between shots (after [`SiegeEvent::ShotResolved`] until the next [`SiegeSim::fire`],
    /// and for good after [`SiegeEvent::OutOfAmmo`]): [`SiegeSim::step`] then moves nothing, so
    /// an attempt's outcome depends only on the shots fired (not on time spent aiming) and no
    /// knock-out or score change can happen after a shot has resolved. Not set after a victory
    /// (the rubble keeps falling for the celebration) or before the first shot.
    pub fn world_held(&self) -> bool {
        self.hold
    }

    /// Override the between-shots freeze (tests and debugging: lets the world keep simulating
    /// while aiming to check that everything really had come to rest).
    pub fn set_world_hold(&mut self, hold: bool) {
        self.hold = hold;
    }

    /// Launch a shot. Refused (returns false, nothing changes) unless the sim is in
    /// [`SiegePhase::Aiming`] and the loadout still has a shot of `cmd.ammo`.
    pub fn fire(&mut self, cmd: LaunchCommand) -> bool {
        if self.phase != SiegePhase::Aiming || !self.ammo_left.take(cmd.ammo) {
            return false;
        }
        self.shots_fired += 1;
        self.stats.shots_fired += 1;
        if cmd.ammo == AmmoKind::OrnamentBomb {
            self.stats.bombs_used += 1;
        }
        self.shot = ShotSummary {
            shot_index: self.shots_fired,
            ammo: Some(cmd.ammo),
            ..ShotSummary::default()
        };
        self.shot_open = true;
        self.last_shot = Some(cmd);
        self.last_impact_pos = None;
        self.first_impact_pos = None;
        self.last_flight_path.clear();
        self.last_flight_path.push(LAUNCH_ORIGIN);
        self.path_tick = 0;
        for e in &mut self.elves {
            e.wobbled_notified = false;
        }
        self.projectiles.clear();
        self.projectiles.push(Projectile::from_launch(cmd));
        self.phase = SiegePhase::InFlight;
        self.hold = false;
        self.shot_timer = 0.0;
        self.quiet_timer = 0.0;
        self.activity_timer = 0.0;
        self.event_timer = 0.0;
        self.catapult_arm_anim = 1.0;
        self.events
            .push(SiegeEvent::CatapultFired { ammo: cmd.ammo });
        true
    }

    /// Use the in-flight tap ability of the current shot (once per shot, before first contact):
    /// Snowball boosts, Splitter splits, Ornament Bomb detonates, Icicle dives.
    /// Returns false if nothing happened.
    pub fn trigger_ability(&mut self) -> bool {
        if self.phase != SiegePhase::InFlight {
            return false;
        }
        let Some(idx) = self.projectiles.iter().position(|p| p.can_use_ability()) else {
            return false;
        };
        let spec = self.projectiles[idx].spec();
        let pos = self.projectiles[idx].pos;
        let vel = self.projectiles[idx].vel;
        let speed = vel.length();
        self.projectiles[idx].ability_used = true;
        match spec.ability {
            Ability::Boost {
                mult,
                min_speed,
                max_speed,
            } => {
                if speed < 1e-3 {
                    return false;
                }
                let new_speed = (speed * mult).max(min_speed).min(max_speed.max(speed));
                self.projectiles[idx].vel = vel * (new_speed / speed);
            }
            Ability::Split { count, fan_rad } => {
                if count == 0 {
                    return false;
                }
                self.split_projectile(idx, count, fan_rad, 0.0);
            }
            Ability::Detonate => {
                let Some(blast) = spec.blast else {
                    return false;
                };
                self.projectiles[idx].active = false;
                self.note_first_impact(pos);
                self.pending_blasts.push(PendingBlast {
                    pos,
                    spec: blast,
                    keg: false,
                });
            }
            Ability::Dive {
                angle_rad,
                min_speed,
            } => {
                self.projectiles[idx].vel = dive_velocity(vel, angle_rad, min_speed);
                self.projectiles[idx].dived = true;
            }
        }
        self.shot.ability_used = true;
        self.activity_timer = 0.0;
        self.event_timer = 0.0;
        self.events.push(SiegeEvent::AbilityTriggered {
            ammo: spec.kind,
            pos,
        });
        true
    }

    /// Replace projectile `idx` by `count` fragments fanned `fan_rad` apart around its heading,
    /// each at its speed (but at least `min_speed`).
    fn split_projectile(&mut self, idx: usize, count: u8, fan_rad: f32, min_speed: f32) {
        let parent = self.projectiles[idx].clone();
        let (pos, vel) = (parent.pos, parent.vel);
        let speed = vel.length().max(min_speed);
        let heading = if vel.length_squared() > 1e-4 {
            vel.y.atan2(vel.x)
        } else {
            std::f32::consts::FRAC_PI_2
        };
        let mid = (count as f32 - 1.0) * 0.5;
        let mut fragments: Vec<Projectile> = (0..count)
            .map(|i| {
                let off = (i as f32 - mid) * fan_rad;
                let a = heading + off;
                let dir = Vec2::new(a.cos(), a.sin());
                let side = Vec2::new(-heading.sin(), heading.cos());
                let mut f = Projectile::with_spec(
                    &SPLITTER_FRAGMENT,
                    true,
                    pos + side * ((i as f32 - mid) * 0.16),
                    dir * speed,
                );
                f.pos.y = f.pos.y.max(f.radius);
                f.age = parent.age;
                f.ang_vel = parent.ang_vel * 1.4;
                f
            })
            .collect();
        // The middle fragment takes the parent's slot so it stays the primary projectile.
        let mid_idx = (count as usize) / 2;
        self.projectiles[idx] = fragments.swap_remove(mid_idx);
        self.projectiles.extend(fragments);
    }

    fn note_first_impact(&mut self, pos: Vec2) {
        if self.first_impact_pos.is_none() {
            self.first_impact_pos = Some(pos);
            self.last_impact_pos = Some(pos);
        }
        self.activity_timer = 0.0;
        self.event_timer = 0.0;
    }

    fn add_score(&mut self, pts: u32, popup: Option<(Vec2, &'static str)>) {
        // The result is final once the fort is cleared; late rubble does not change it.
        if self.phase == SiegePhase::Victory || pts == 0 {
            return;
        }
        self.score += pts;
        self.shot.points += pts;
        if let Some((pos, tag)) = popup {
            self.events.push(SiegeEvent::ScorePopup { pos, pts, tag });
        }
    }

    /// Advance the simulation by one fixed step (`dt` must be [`STEP_DT`] in the game).
    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        if self.catapult_arm_anim > 0.0 {
            self.catapult_arm_anim = (self.catapult_arm_anim - dt * 2.4).max(0.0);
        }
        for e in &mut self.elves {
            if e.knocked {
                e.ko_time += dt;
            }
        }

        if self.hold {
            // Between shots the world holds its breath: nothing moves, nothing is scored, and
            // no gameplay timer runs (only the cosmetic ones above).
            return;
        }
        for e in &mut self.elves {
            for cd in &mut e.dmg_cooldown {
                *cd = (*cd - dt).max(0.0);
            }
            if let Some((_, age)) = &mut e.last_hit {
                *age += dt;
            }
        }
        self.wake_unsupported_sleepers();

        let sub_dt = dt / (SUBSTEPS as f32);
        for _ in 0..SUBSTEPS {
            self.tick_keg_fuses(sub_dt);
            self.process_pending_blasts();
            self.integrate_velocities(sub_dt);
            self.step_projectiles_swept(sub_dt);
            self.solve_block_contacts(sub_dt);
            self.resolve_elf_collisions(sub_dt);
            self.integrate_positions(sub_dt);
            self.update_sleep_states(sub_dt);
            self.cleanup_destroyed_blocks();
            self.release_unanchored_blocks(sub_dt);
            self.record_flight_path();
        }

        self.update_elf_recovery(dt);
        self.update_projectile_lifecycle(dt);
        self.update_phase(dt);
    }

    fn record_flight_path(&mut self) {
        if !self.shot_open || self.last_flight_path.len() >= MAX_PATH_POINTS {
            return;
        }
        self.path_tick += 1;
        if self.path_tick % PATH_SAMPLE_SUBSTEPS != 0 {
            return;
        }
        if let Some(p) = self.projectiles.iter().find(|p| p.active && !p.resting) {
            self.last_flight_path.push(p.pos);
        }
    }

    /// "Knocked down = out": a living elf left lying is knocked out after [`KNOCKDOWN_KO_TIME`]
    /// (a captain's helmet buys exactly one reprieve), an elf that comes to rest well below its
    /// perch is out, and so is one hurled out of the world.
    fn update_elf_recovery(&mut self, dt: f32) {
        let right_oob = self.fort_max_x + 16.0;
        let mut kos: Vec<(usize, KoCause)> = Vec::new();
        let mut saves: Vec<usize> = Vec::new();
        for e in &mut self.elves {
            if e.knocked {
                continue;
            }
            e.helmet_save = (e.helmet_save - dt).max(0.0);
            if e.pos.x < -18.0 || e.pos.x > right_oob || e.pos.y < -2.0 {
                kos.push((e.id, KoCause::Fall));
                continue;
            }
            if !e.awake {
                continue;
            }
            let slow = e.vel.length_squared() < 1.2 * 1.2 && e.ang_vel.abs() < 5.0;
            if slow {
                // Keep the angle in (-pi, pi] so "which way is up" is well defined after tumbling.
                e.angle = wrap_pi(e.angle);
            }
            // Bearing a real load (standing or lying) for a moment is fatal: crushed.
            if e.pinned {
                e.pinned_timer += dt;
                if e.pinned_timer >= PINNED_KO_TIME {
                    kos.push((e.id, KoCause::Crushed));
                    continue;
                }
            } else {
                e.pinned_timer = (e.pinned_timer - dt).max(0.0);
            }
            let lying = wrap_pi(e.angle).abs() > ELF_LYING_ANGLE;
            if lying && slow {
                e.down_timer += dt;
                if !e.getting_up && e.down_timer >= KNOCKDOWN_KO_TIME {
                    if e.helmet_intact || e.helmet_save > 0.0 {
                        e.getting_up = true;
                        e.helmet_save = 0.0;
                        if e.helmet_intact {
                            saves.push(e.id);
                        }
                    } else {
                        let recent = e.last_hit.filter(|h| h.1 < 4.0).map(|h| h.0);
                        let cause = match recent {
                            _ if e.pinned => KoCause::Crushed,
                            Some(src) => KoCause::from_source(src),
                            None => KoCause::Fall,
                        };
                        kos.push((e.id, cause));
                    }
                }
                if e.getting_up {
                    if e.down_timer >= GET_UP_LIMIT {
                        kos.push((
                            e.id,
                            if e.pinned {
                                KoCause::Crushed
                            } else {
                                KoCause::Fall
                            },
                        ));
                    } else if e.grounded && !e.pinned {
                        e.ang_vel = -e.angle.signum() * 3.4;
                    }
                }
            } else if !lying {
                e.down_timer = 0.0;
                e.getting_up = false;
                if e.grounded && slow {
                    if e.perch_y - e.pos.y >= PERCH_FALL_KO {
                        kos.push((e.id, KoCause::Fall));
                    } else {
                        e.perch_y = e.pos.y;
                    }
                }
            }
        }
        for id in saves {
            let e = &mut self.elves[id];
            e.helmet_intact = false;
            let pos = e.head_world_pos();
            self.shot.helmets_popped += 1;
            self.activity_timer = 0.0;
            self.event_timer = 0.0;
            self.events
                .push(SiegeEvent::HelmetPopped { elf_id: id, pos });
            self.add_score(HELMET_POP_POINTS, Some((pos, "HELMET OFF!")));
        }
        for (id, cause) in kos {
            self.knock_out(id, cause);
        }
    }

    /// Sleeping bodies are not simulated, so make sure none is left hanging in the air when its
    /// support has crept or been taken away without a noticeable shove: a sleeping elf with
    /// nothing under it wakes up (and falls).
    fn wake_unsupported_sleepers(&mut self) {
        for i in 0..self.elves.len() {
            if self.elves[i].awake {
                continue;
            }
            let e = &self.elves[i];
            let (foot, head) = e.capsule_endpoints();
            let reach = e.radius + 0.03;
            let low = if foot.y <= head.y { foot } else { head };
            let supported = foot.y < reach
                || head.y < reach
                || self.blocks.iter().any(|b| {
                    if b.destroyed {
                        return false;
                    }
                    let (bmin, bmax) = b.aabb();
                    if bmax.x < low.x - reach
                        || bmin.x > low.x + reach
                        || bmax.y < low.y - reach
                        || bmin.y > low.y + reach
                    {
                        return false;
                    }
                    [foot, head]
                        .iter()
                        .any(|&c| circle_vs_obb(c, reach, b).is_some_and(|(n, _, _)| n.y < -0.3))
                });
            if !supported {
                self.elves[i].wake();
            }
        }
        // A spent projectile whose resting place has gone falls again.
        for p in &mut self.projectiles {
            if !p.active || !p.resting || p.pos.y <= p.radius + 0.05 {
                continue;
            }
            let reach = p.radius + 0.06;
            let held = self
                .blocks
                .iter()
                .any(|b| !b.destroyed && circle_vs_obb(p.pos, reach, b).is_some());
            if !held {
                p.resting = false;
                p.rest_timer = 0.0;
            }
        }
    }

    fn update_projectile_lifecycle(&mut self, dt: f32) {
        // An untapped Splitter is not a dud: it bursts into its fragments on its first impact.
        while let Some(idx) = self
            .projectiles
            .iter()
            .position(|p| p.active && p.burst_pending)
        {
            self.projectiles[idx].burst_pending = false;
            if let Ability::Split { count, .. } = self.projectiles[idx].spec().ability
                && count > 0
            {
                let pos = self.projectiles[idx].pos;
                self.split_projectile(idx, count, IMPACT_BURST_FAN, IMPACT_BURST_MIN_SPEED);
                self.activity_timer = 0.0;
                self.event_timer = 0.0;
                self.events.push(SiegeEvent::AbilityTriggered {
                    ammo: AmmoKind::Splitter,
                    pos,
                });
            }
        }
        let right_oob = self.fort_max_x + 14.0;
        let mut blasts: Vec<PendingBlast> = Vec::new();
        for p in &mut self.projectiles {
            if !p.active {
                continue;
            }
            for hit in &mut p.recent_elf_hits {
                hit.1 -= dt;
            }
            p.recent_elf_hits.retain(|h| h.1 > 0.0);

            let spec = p.spec();
            let oob = p.pos.x > right_oob || p.pos.x < -16.5 || p.pos.y < -3.0;
            // A dive ends in a shatter: once the diving Icicle has been stopped (by the floor of
            // the bunker it has just opened, usually) it bursts into shards that catch whoever
            // is standing next to it. Rock and stone still shield, as from any blast.
            if p.dived && p.impacted && p.vel.length() < DIVE_SHATTER_SPEED {
                blasts.push(PendingBlast {
                    pos: Vec2::new(p.pos.x, p.pos.y.max(p.radius)),
                    spec: DIVE_SHATTER,
                    keg: false,
                });
                p.active = false;
                continue;
            }
            if oob || p.age > 9.0 {
                // A bomb is never silently wasted: it goes off where it left play.
                if let Some(blast) = spec.blast {
                    blasts.push(PendingBlast {
                        pos: Vec2::new(p.pos.x, p.pos.y.max(p.radius)),
                        spec: blast,
                        keg: false,
                    });
                }
                p.active = false;
                continue;
            }
            if p.resting {
                continue;
            }
            if p.impacted && p.vel.length_squared() < SPENT_SPEED * SPENT_SPEED {
                p.rest_timer += dt;
                if p.rest_timer > SPENT_TIME {
                    if let Some(blast) = spec.blast {
                        // Dud guard: a bomb that somehow came to rest still explodes.
                        blasts.push(PendingBlast {
                            pos: p.pos,
                            spec: blast,
                            keg: false,
                        });
                        p.active = false;
                    } else {
                        p.resting = true;
                        p.vel = Vec2::ZERO;
                        p.ang_vel = 0.0;
                    }
                }
            } else {
                p.rest_timer = 0.0;
            }
        }
        self.pending_blasts.extend(blasts);
    }

    fn is_calm(&self) -> bool {
        if !self.pending_blasts.is_empty() {
            return false;
        }
        if self
            .blocks
            .iter()
            .any(|b| !b.destroyed && (b.fuse_timer.is_some() || b.release_in.is_some()))
        {
            return false;
        }
        // Calm means *still*, not merely slow: a stack in the slow first phase of toppling
        // doubles its speed several times within the quiet period and so never passes for calm.
        let blocks_calm = self
            .blocks
            .iter()
            .filter(|b| !b.destroyed && b.awake)
            .all(BlockBody::is_still);
        blocks_calm && self.elves_stable(0.32)
    }

    /// Every living elf that is awake is on its feet, supported and slower than `max_speed`
    /// (knocked-out elves only need to have stopped tumbling).
    fn elves_stable(&self, max_speed: f32) -> bool {
        self.elves.iter().filter(|e| e.awake).all(|e| {
            let speed = e.vel.length() + e.ang_vel.abs() * 0.22;
            if e.knocked {
                speed < KO_TUMBLE_SPEED
            } else {
                speed < max_speed && e.grounded && e.angle.abs() <= ELF_LYING_ANGLE
            }
        })
    }

    /// Something is visibly still going on (a collapse in progress, an elf in the air or on its
    /// back awaiting the count): keeps the stall timer from ending the shot.
    fn significant_motion(&mut self) -> bool {
        // A body counts only if it is fast *and* has actually gone somewhere since it last
        // counted: a block wedged against something and twitching in place (a contact limit
        // cycle) must not hold the shot open for ever.
        fn travelled(reference: &mut (Vec2, f32), pos: Vec2, angle: f32) -> bool {
            let moved = pos.distance(reference.0) > MOTION_MIN_TRAVEL
                || (angle - reference.1).abs() > MOTION_MIN_TURN;
            if moved {
                *reference = (pos, angle);
            }
            moved
        }
        let mut any = false;
        for b in &mut self.blocks {
            if !b.destroyed
                && b.awake
                && b.vel.length() + b.ang_vel.abs() * 0.35 > 0.8
                && travelled(&mut b.motion_ref, b.pos, b.angle)
            {
                any = true;
            }
        }
        for e in &mut self.elves {
            if !e.awake {
                continue;
            }
            let speed = e.vel.length() + e.ang_vel.abs() * 0.22;
            if e.knocked {
                if speed > KO_TUMBLE_SPEED && travelled(&mut e.motion_ref, e.pos, e.angle) {
                    any = true;
                }
            } else if e.angle.abs() > ELF_LYING_ANGLE && !e.getting_up {
                // A living elf on its way down: its fate is still open.
                any = true;
            } else if speed > 1.0 && travelled(&mut e.motion_ref, e.pos, e.angle) {
                any = true;
            }
        }
        any
    }

    fn update_phase(&mut self, dt: f32) {
        // Victory the moment the last elf is down, whatever else is going on.
        if self.phase != SiegePhase::Victory
            && !self.elves.is_empty()
            && self.remaining_elves() == 0
        {
            self.finish_level(true);
            return;
        }
        if !matches!(self.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            return;
        }
        self.shot_timer += dt;
        self.activity_timer += dt;

        self.event_timer += dt;
        let flying = self.projectile_live();
        if flying {
            self.activity_timer = 0.0;
            self.event_timer = 0.0;
        }
        if self.phase == SiegePhase::InFlight && !flying {
            self.phase = SiegePhase::Settling;
        }
        if self.phase != SiegePhase::Settling {
            return;
        }
        // Motion alone (no impact, break, hit or knock-out) keeps the shot open only for so
        // long: a body hopping on an edge for ever is not a collapse.
        if self.significant_motion() && self.event_timer < MOTION_ONLY_LIMIT {
            self.activity_timer = 0.0;
        }
        if !flying && self.is_calm() {
            self.quiet_timer += dt;
        } else {
            self.quiet_timer = 0.0;
        }
        let stall_time = if self.ammo_left.is_empty() {
            SETTLE_STALL_TIME_LAST_SHOT
        } else {
            SETTLE_STALL_TIME
        };
        let stalled = !flying
            && self.activity_timer > stall_time
            && (self.elves_stable(1.0) || self.activity_timer > SETTLE_STALL_UNSTABLE);
        if self.quiet_timer >= SETTLE_QUIET_TIME || stalled || self.shot_timer > SHOT_HARD_CAP {
            self.resolve_shot();
        }
    }

    /// Whether block `idx` has something (ground, another block, an elf) within a few centimetres
    /// beneath it.
    fn block_is_supported(&self, idx: usize) -> bool {
        const REACH: f32 = 0.04;
        let b = &self.blocks[idx];
        if b.is_frozen() || b.world_corners().iter().any(|c| c.y < REACH) {
            return true;
        }
        let mut lowered = b.clone();
        lowered.pos.y -= REACH;
        self.blocks
            .iter()
            .enumerate()
            .any(|(j, o)| j != idx && !o.destroyed && sat_obb_obb_manifold(&lowered, o).is_some())
            || self.elves.iter().any(|e| {
                let (foot, head) = e.capsule_endpoints();
                [foot, head, e.pos]
                    .iter()
                    .any(|&c| circle_vs_obb(c, e.radius + REACH, &lowered).is_some())
            })
    }

    fn close_shot(&mut self) {
        if self.shot_open {
            self.shot_open = false;
            self.last_shot_summary = Some(self.shot);
            self.events
                .push(SiegeEvent::ShotResolved { summary: self.shot });
        }
    }

    fn resolve_shot(&mut self) {
        self.projectiles.clear();
        self.close_shot();
        // Freeze the world until the next shot: the outcome of an attempt depends only on the
        // shots fired, never on how long the player spends aiming, and nothing is knocked out or
        // scored between shots. Bodies still awake pick up where they left off on the next fire.
        // Everything that has come to rest is put to sleep, all at once (bodies in a pile
        // otherwise keep nudging each other awake), so the fort the player aims at is exactly the
        // fort the next shot meets.
        self.hold = true;
        for i in 0..self.blocks.len() {
            let b = &self.blocks[i];
            // (A block caught momentarily still in mid-air stays awake and falls on next fire.)
            if !b.destroyed
                && b.awake
                && b.fuse_timer.is_none()
                && b.is_still()
                && self.block_is_supported(i)
            {
                self.blocks[i].go_to_sleep();
            }
        }
        for e in &mut self.elves {
            let still = e.vel.length() + e.ang_vel.abs() * 0.22 < 0.32;
            if e.awake && still && (e.knocked || (e.grounded && e.angle.abs() < ELF_LYING_ANGLE)) {
                e.go_to_sleep();
            }
        }
        if self.ammo_left.is_empty() {
            self.phase = SiegePhase::OutOfAmmo;
            let result = self.make_result(false, 0);
            self.result = Some(result);
            self.events.push(SiegeEvent::OutOfAmmo { result });
        } else {
            self.phase = SiegePhase::Aiming;
            self.latch_wind();
        }
    }

    fn finish_level(&mut self, victory: bool) {
        self.close_shot();
        let bonus = if victory {
            self.ammo_left.total() * UNUSED_SHOT_BONUS
        } else {
            0
        };
        self.score += bonus;
        let result = self.make_result(victory, bonus);
        self.result = Some(result);
        if victory {
            self.phase = SiegePhase::Victory;
            self.events.push(SiegeEvent::Victory { result });
        } else {
            self.phase = SiegePhase::OutOfAmmo;
            self.events.push(SiegeEvent::OutOfAmmo { result });
        }
    }

    fn make_result(&self, victory: bool, ammo_bonus: u32) -> LevelResult {
        let def = self.fort.def();
        let par = def.par_shots as u32;
        let stars = star_rating(victory, self.shots_fired, par, def.challenge, &self.stats);
        LevelResult {
            victory,
            score: self.score,
            stars,
            shots_used: self.shots_fired,
            par_shots: par,
            within_par: victory && self.shots_fired <= par,
            challenge: def.challenge,
            challenge_met: victory && def.challenge.is_some_and(|c| c.is_met(&self.stats)),
            ammo_bonus,
            elves_left: self.remaining_elves() as u32,
            stats: self.stats,
        }
    }

    fn tick_keg_fuses(&mut self, dt: f32) {
        let mut detonated: Vec<(Vec2, Vec2)> = Vec::new();
        for b in self.blocks.iter_mut() {
            if b.destroyed {
                continue;
            }
            if let Some(ref mut fuse) = b.fuse_timer {
                *fuse -= dt;
                if *fuse <= 0.0 {
                    b.destroyed = true;
                    detonated.push((b.pos, b.half));
                }
            }
        }
        for (pos, half) in detonated {
            self.shot.kegs += 1;
            self.shot.blocks_broken += 1;
            let nth = self.shot.kegs;
            self.stats.best_keg_chain = self.stats.best_keg_chain.max(nth);
            self.add_score(BlockMaterial::OrnamentKeg.props().break_score, None);
            let chain = keg_chain_points(nth);
            if chain > 0 {
                self.add_score(chain, Some((pos, keg_chain_tag(nth))));
            }
            self.events.push(SiegeEvent::BlockBroken {
                pos,
                material: BlockMaterial::OrnamentKeg,
                fractured: false,
            });
            self.wake_above(pos.x, pos.y, half.x);
            self.wake_region(pos, 2.8);
            self.pending_blasts.push(PendingBlast {
                pos,
                spec: KEG_BLAST,
                keg: true,
            });
        }
    }

    fn wake_region(&mut self, center: Vec2, radius: f32) {
        let r2 = radius * radius;
        for b in &mut self.blocks {
            if b.pos.distance_squared(center) <= r2 {
                b.wake();
            }
        }
        for e in &mut self.elves {
            if e.pos.distance_squared(center) <= r2 {
                e.wake();
            }
        }
    }

    fn wake_above(&mut self, x: f32, y: f32, half_x: f32) {
        for b in &mut self.blocks {
            if b.pos.y >= y - 0.12 && (b.pos.x - x).abs() <= half_x + b.half.x + 0.35 {
                b.wake();
            }
        }
        for e in &mut self.elves {
            if e.pos.y >= y - 0.12 && (e.pos.x - x).abs() <= half_x + e.radius + 0.45 {
                e.wake();
            }
        }
    }

    fn process_pending_blasts(&mut self) {
        if self.pending_blasts.is_empty() {
            return;
        }
        let blasts = std::mem::take(&mut self.pending_blasts);
        for blast in blasts {
            let origin = blast.pos;
            let radius = blast.spec.radius;
            let force = blast.spec.force;
            let src = DamageSource::Blast { keg: blast.keg };
            self.last_impact_pos = Some(origin);
            self.activity_timer = 0.0;
            self.event_timer = 0.0;
            self.events.push(SiegeEvent::Explosion {
                pos: origin,
                radius,
                keg: blast.keg,
            });
            self.wake_region(origin, radius * 1.45);

            for idx in 0..self.blocks.len() {
                let b = &mut self.blocks[idx];
                if b.destroyed || b.is_static() {
                    continue;
                }
                // Distance to the nearest point of the box, not its centre: long beams and big
                // slabs are caught by blasts that reach any part of them.
                let dist = b.closest_point(origin).distance(origin);
                if dist > radius {
                    continue;
                }
                // Solid cover between the blast and the block (the nearest point of it) soaks up
                // most of the blast, exactly as it does for elves.
                let near = b.closest_point(origin);
                let covered = self.blocks.iter().enumerate().any(|(j, c)| {
                    j != idx
                        && !c.destroyed
                        && !c.is_shard
                        && matches!(
                            c.material,
                            BlockMaterial::Bedrock | BlockMaterial::FruitcakeStone
                        )
                        && segment_hits_obb(origin, near, c, 0.06)
                });
                let (dmg_scale, shove_scale) = if covered {
                    (BLAST_COVER_DAMAGE, BLAST_COVER_SHOVE)
                } else {
                    (1.0, 1.0)
                };
                let b = &mut self.blocks[idx];
                b.wake();
                let falloff = (1.0 - dist / radius).powf(0.88);
                let diff = b.pos - origin;
                let dir = if diff.length_squared() > 1e-6 {
                    (diff.normalize() + Vec2::new(0.0, 0.32)).normalize()
                } else {
                    Vec2::Y
                };
                // Velocity change capped so featherweight blocks cannot be launched at tunnelling speed.
                if !b.pinned {
                    let dv = (force * falloff * b.inv_mass * 0.72).min(MAX_BLAST_DV) * shove_scale;
                    b.vel += dir * dv;
                    b.ang_vel += (diff.x.signum() * -5.2)
                        * falloff
                        * shove_scale
                        * (1.0 / b.mass.sqrt().max(0.6));
                }
                let dmg =
                    blast.spec.block_dmg * falloff * dmg_scale * b.material.props().blast_dmg_mult;
                self.damage_block(idx, dmg, src);
            }

            for elf_id in 0..self.elves.len() {
                let e = &self.elves[elf_id];
                let (foot, head) = e.capsule_endpoints();
                let cp = closest_point_on_segment(origin, foot, head);
                let diff = cp - origin;
                let dist = (diff.length() - e.radius).max(0.0);
                if dist > radius {
                    continue;
                }
                // Solid cover (terrain, fruitcake stone) between the blast and the elf soaks up
                // most of it: bunkers have to be opened before they can be bombed out.
                let covered = self.blast_is_covered(origin, e.pos);
                let e = &mut self.elves[elf_id];
                let (dmg_scale, shove_scale) = if covered {
                    (BLAST_COVER_DAMAGE, BLAST_COVER_SHOVE)
                } else {
                    (1.0, 1.0)
                };
                let falloff = (1.0 - dist / radius).clamp(0.0, 1.0);
                let dir = if diff.length_squared() > 1e-6 {
                    (diff.normalize() + Vec2::new(0.0, 0.56)).normalize()
                } else {
                    Vec2::Y
                };
                // Apply blast slightly off-center toward the closer end for dramatic cartwheels!
                let hit_pt = cp + Vec2::new(0.0, 0.14);
                let impulse =
                    (force * falloff * 0.52).min(MAX_BLAST_DV_ELF * ELF_MASS) * shove_scale;
                e.wake();
                e.apply_impulse(dir * impulse, hit_pt);
                let extra_spin = if dir.x >= 0.0 { -5.5 } else { 5.5 } * falloff * shove_scale;
                e.ang_vel = (e.ang_vel + extra_spin).clamp(-16.0, 16.0);
                self.damage_elf(elf_id, blast.spec.elf_dmg * falloff * dmg_scale, src);
            }
        }
    }

    /// True when a standing Bedrock or Fruitcake Stone block lies on the straight line from a
    /// blast at `origin` to `target` (boxes are shrunk slightly so a blast on a surface is not
    /// "inside" the block it went off against).
    pub fn blast_is_covered(&self, origin: Vec2, target: Vec2) -> bool {
        self.blocks.iter().any(|b| {
            !b.destroyed
                && !b.is_shard
                && matches!(
                    b.material,
                    BlockMaterial::Bedrock | BlockMaterial::FruitcakeStone
                )
                && segment_hits_obb(origin, target, b, 0.06)
        })
    }

    /// The single entry point for block damage. Returns true if the block's HP is now exhausted
    /// (it is removed, or its keg fuse lit, at the end of the substep).
    /// Static terrain and destroyed blocks ignore damage; freshly fractured shards ignore
    /// collision damage for a brief grace window.
    pub fn damage_block(&mut self, idx: usize, amount: f32, src: DamageSource) -> bool {
        let Some(b) = self.blocks.get_mut(idx) else {
            return false;
        };
        if b.destroyed || b.is_static() || amount <= 0.0 {
            return false;
        }
        let collision = matches!(src, DamageSource::BlockImpact | DamageSource::Crush);
        if collision && b.fracture_grace > 0.0 {
            return false;
        }
        b.hp -= amount;
        b.hp <= 0.0
    }

    /// The single entry point for elf damage. Applies the per-source cooldown and the captain's
    /// helmet (pops on the first blockable hit of at least [`HELMET_POP_THRESHOLD`], absorbing
    /// [`HELMET_ABSORB`]). Returns true if this call knocked the elf out.
    pub fn damage_elf(&mut self, elf_id: usize, amount: f32, src: DamageSource) -> bool {
        let Some(e) = self.elves.get_mut(elf_id) else {
            return false;
        };
        e.wake();
        if e.knocked || amount <= 0.0 {
            return false;
        }
        let cooldown = src.elf_cooldown();
        if cooldown > 0.0 {
            let slot = &mut e.dmg_cooldown[src.slot()];
            if *slot > 0.0 {
                return false;
            }
            *slot = cooldown;
        }

        let mut dmg = amount;
        let mut popped = None;
        if e.helmet_intact && src.helmet_blocks() && amount >= HELMET_POP_THRESHOLD {
            e.helmet_intact = false;
            e.helmet_save = HELMET_SAVE_TIME;
            dmg = (amount - HELMET_ABSORB).max(0.0);
            popped = Some(e.head_world_pos());
        }
        e.hp -= dmg;
        e.last_hit = Some((src, 0.0));
        let (hp, hp_frac, head) = (e.hp, (e.hp / e.max_hp).clamp(0.0, 1.0), e.head_world_pos());
        if let Some(pos) = popped {
            self.shot.helmets_popped += 1;
            self.activity_timer = 0.0;
            self.event_timer = 0.0;
            self.events.push(SiegeEvent::HelmetPopped { elf_id, pos });
            if hp > 0.0 {
                // (A blow that goes straight through the helmet to a KO just pays the KO.)
                self.add_score(HELMET_POP_POINTS, Some((pos, "HELMET OFF!")));
            }
        }
        if hp <= 0.0 {
            self.knock_out(elf_id, KoCause::from_source(src));
            true
        } else {
            if dmg >= HURT_EVENT_MIN && src != DamageSource::Crush {
                self.activity_timer = 0.0;
                self.event_timer = 0.0;
                self.events.push(SiegeEvent::ElfHurt {
                    elf_id,
                    pos: head,
                    amount: dmg,
                    hp_frac,
                });
                self.add_score(hurt_points(dmg), Some((head, "OUCH!")));
            }
            false
        }
    }

    fn knock_out(&mut self, elf_id: usize, cause: KoCause) {
        let Some(e) = self.elves.get_mut(elf_id) else {
            return;
        };
        if e.knocked {
            return;
        }
        e.knocked = true;
        e.ko_cause = Some(cause);
        e.ko_time = 0.0;
        e.hp = e.hp.min(0.0);
        e.wake();
        let pos = e.pos;
        let head = e.head_world_pos();
        let kind = e.kind;

        self.shot.kos += 1;
        let nth = self.shot.kos;
        if cause.is_indirect() {
            self.shot.indirect_kos += 1;
            self.stats.indirect_kos += 1;
        }
        self.stats.best_multi_ko = self.stats.best_multi_ko.max(nth);
        self.activity_timer = 0.0;
        self.event_timer = 0.0;
        self.events.push(SiegeEvent::ElfKnocked {
            elf_id,
            pos,
            cause,
            combo: nth,
        });
        self.add_score(
            ko_points(kind, nth, cause),
            Some((head, ko_tag(nth, cause))),
        );
    }

    fn integrate_velocities(&mut self, dt: f32) {
        let wind_x = self.wind_x;
        for p in &mut self.projectiles {
            if p.active && !p.resting {
                p.age += dt;
                let spec = p.spec();
                ballistic_accelerate(&mut p.vel, p.pos.y, spec, wind_x, dt);
            }
        }

        for b in &mut self.blocks {
            if b.destroyed {
                continue;
            }
            if b.fracture_grace > 0.0 {
                b.fracture_grace = (b.fracture_grace - dt).max(0.0);
            }
            if !b.awake {
                continue;
            }
            b.vel.y -= GRAVITY * dt;
            // Very light air damping (keep real kinetic energy!)
            let lin_damp = (1.0 - 0.06 * dt).max(0.0);
            let ang_damp = (1.0 - 0.16 * dt).max(0.0);
            b.vel *= lin_damp;
            b.ang_vel *= ang_damp;
        }

        for e in &mut self.elves {
            if !e.awake {
                continue;
            }
            e.vel.y -= GRAVITY * dt;
            e.vel *= (1.0 - 0.08 * dt).max(0.0);
            e.ang_vel *= (1.0 - 0.28 * dt).max(0.0);

            // Living elves planted on their boots have a two-foot stance that overcomes
            // inverted-pendulum gravity torque for small tilts (<27°); push past ~27° and they topple!
            if !e.knocked && e.grounded && e.angle.abs() < 0.48 {
                let balance_alpha = -e.angle * 82.0 - e.ang_vel * 11.5;
                e.ang_vel = (e.ang_vel + balance_alpha * dt).clamp(-16.0, 16.0);
            }
        }
    }

    /// Swept / substepped projectile movement + collision resolution (prevents tunneling through thin pillars).
    fn step_projectiles_swept(&mut self, dt: f32) {
        let mut projectiles = std::mem::take(&mut self.projectiles);
        for p in &mut projectiles {
            if !p.active || p.resting {
                continue;
            }
            let travel = p.vel.length() * dt;
            let max_step = (p.radius * 0.28).max(0.06);
            let micro_steps = ((travel / max_step).ceil() as usize).clamp(1, 6);
            let micro_dt = dt / (micro_steps as f32);
            for _ in 0..micro_steps {
                if !p.active {
                    break;
                }
                p.pos += p.vel * micro_dt;
                p.angle += p.ang_vel * micro_dt;
                self.resolve_projectile_collisions(p, micro_dt);
            }
        }
        // Nothing above touches `self.projectiles`, so this restores the list unchanged in order.
        self.projectiles = projectiles;
    }

    /// 2-point contact manifold Sequential Impulse solver (accumulated normal + static/dynamic Coulomb friction).
    fn solve_block_contacts(&mut self, dt: f32) {
        let n = self.blocks.len();
        let mut ground_contacts: Vec<GroundContact> = Vec::with_capacity(n * 2);
        let mut pair_contacts: Vec<PairContact> = Vec::with_capacity(n * 3);
        let mut wake_list: Vec<(f32, f32, f32)> = Vec::new();

        // 1. Collect ground contact points (up to 2 corners per resting/colliding block)
        for i in 0..n {
            let b = &self.blocks[i];
            if b.destroyed || !b.awake {
                continue;
            }
            let props = b.material.props();
            let corners = b.world_corners();
            for c in corners {
                if c.y < 0.002 {
                    let pen = (-c.y).max(0.0);
                    let pt = Vec2::new(c.x, 0.0);
                    let vn = b.velocity_at(pt).y;
                    let rest = if -vn > 1.8 { props.restitution } else { 0.0 };
                    let mu_s = (props.static_friction * GROUND_STATIC_FRICTION).sqrt();
                    let mu_d = (props.dynamic_friction * GROUND_DYNAMIC_FRICTION).sqrt();
                    ground_contacts.push(GroundContact {
                        body: i,
                        point: pt,
                        pen,
                        jn_acc: 0.0,
                        jt_acc: 0.0,
                        restitution: rest,
                        mu_s,
                        mu_d,
                        init_vn: vn,
                    });
                }
            }
        }

        // 2. Collect OBB-vs-OBB 2-point clipped contact manifolds
        let aabbs: Vec<(Vec2, Vec2)> = self.blocks.iter().map(|b| b.aabb()).collect();
        for i in 0..n {
            if self.blocks[i].destroyed {
                continue;
            }
            let (amin, amax) = aabbs[i];
            for j in (i + 1)..n {
                if self.blocks[j].destroyed {
                    continue;
                }
                if !self.blocks[i].awake && !self.blocks[j].awake {
                    continue;
                }
                let (bmin, bmax) = aabbs[j];
                if amax.x < bmin.x - 0.01
                    || amin.x > bmax.x + 0.01
                    || amax.y < bmin.y - 0.01
                    || amin.y > bmax.y + 0.01
                {
                    continue;
                }

                let Some(manifold) = sat_obb_obb_manifold(&self.blocks[i], &self.blocks[j]) else {
                    continue;
                };

                // Terrain and pinned blocks can never be woken, so resting on them must not count
                // as "touching a sleeper" (that would reset the awake partner's sleep timer forever).
                let a_awake = self.blocks[i].awake || self.blocks[i].is_frozen();
                let b_awake = self.blocks[j].awake || self.blocks[j].is_frozen();

                // Wake sleeping neighbors on genuine contact velocity or meaningful overlap, and
                // whenever the awake partner is actually moving: a supporter sliding or rotating
                // away must not leave a sleeper floating, whatever the normal velocity says.
                if !a_awake || !b_awake {
                    let mut should_wake = self.blocks[i].is_moving() || self.blocks[j].is_moving();
                    for k in 0..manifold.count {
                        let cp = manifold.points[k];
                        let va = self.blocks[i].velocity_at(cp);
                        let vb = self.blocks[j].velocity_at(cp);
                        let vn = (vb - va).dot(manifold.normal);
                        if vn.abs() > 0.24 || manifold.pens[k] > 0.018 {
                            should_wake = true;
                            break;
                        }
                    }
                    if should_wake {
                        self.blocks[i].wake();
                        self.blocks[j].wake();
                        wake_list.push((
                            self.blocks[i].pos.x,
                            self.blocks[i].pos.y,
                            self.blocks[i].half.x,
                        ));
                        wake_list.push((
                            self.blocks[j].pos.x,
                            self.blocks[j].pos.y,
                            self.blocks[j].half.x,
                        ));
                    } else {
                        continue;
                    }
                }

                let pa = self.blocks[i].material.props();
                let pb = self.blocks[j].material.props();
                let mu_s = (pa.static_friction * pb.static_friction).sqrt();
                let mu_d = (pa.dynamic_friction * pb.dynamic_friction).sqrt();
                let mat_rest = pa.restitution.max(pb.restitution);

                for k in 0..manifold.count {
                    let pt = manifold.points[k];
                    let pen = manifold.pens[k];
                    let va = self.blocks[i].velocity_at(pt);
                    let vb = self.blocks[j].velocity_at(pt);
                    let vn = (vb - va).dot(manifold.normal);
                    let rest = if -vn > 1.9 { mat_rest } else { 0.0 };
                    pair_contacts.push(PairContact {
                        a: i,
                        b: j,
                        normal: manifold.normal,
                        point: pt,
                        pen,
                        jn_acc: 0.0,
                        jt_acc: 0.0,
                        restitution: rest,
                        mu_s,
                        mu_d,
                        init_vn: vn,
                    });
                }
            }
        }

        for (x, y, hx) in wake_list {
            self.wake_above(x, y, hx);
        }

        // 3. Sequential Impulse Velocity Solver (accumulated impulses!)
        let baumgarte = 0.16 / dt.max(1e-4);
        let slop = 0.004;

        // Restitution: the bounce target `-e * init_vn` is held for every iteration (applying it
        // only on the first one lets the later iterations cancel the bounce entirely).
        for _ in 0..VELOCITY_ITERATIONS {
            for c in &mut ground_contacts {
                let b = &mut self.blocks[c.body];
                let r = c.point - b.pos;
                let rn = cross2(r, Vec2::Y);
                let k_n = b.inv_mass + rn * rn * b.inv_inertia;
                let v_pt = b.velocity_at(c.point);
                let vn = v_pt.y;
                let bounce_bias = if c.init_vn < -1.8 {
                    -c.restitution * c.init_vn
                } else {
                    0.0
                };
                let pos_bias = (c.pen - slop).max(0.0) * baumgarte;
                let bias = bounce_bias.max(pos_bias);
                let d_jn = (-vn + bias) / k_n.max(1e-6);
                let jn_new = (c.jn_acc + d_jn).max(0.0);
                let apply_jn = jn_new - c.jn_acc;
                c.jn_acc = jn_new;
                b.apply_impulse(Vec2::new(0.0, apply_jn), c.point);

                // Static vs dynamic Coulomb friction on snow floor
                let v_after = b.velocity_at(c.point);
                let rt = cross2(r, Vec2::X);
                let k_t = b.inv_mass + rt * rt * b.inv_inertia;
                let d_jt = -v_after.x / k_t.max(1e-6);
                let trial = c.jt_acc + d_jt;
                let max_s = c.mu_s * c.jn_acc;
                let max_d = c.mu_d * c.jn_acc;
                let jt_new = if trial.abs() <= max_s {
                    trial
                } else {
                    trial.clamp(-max_d, max_d)
                };
                let apply_jt = jt_new - c.jt_acc;
                c.jt_acc = jt_new;
                b.apply_impulse(Vec2::new(apply_jt, 0.0), c.point);
            }

            for c in &mut pair_contacts {
                let ra = c.point - self.blocks[c.a].pos;
                let rb = c.point - self.blocks[c.b].pos;
                let rna = cross2(ra, c.normal);
                let rnb = cross2(rb, c.normal);
                let inv_sum = self.blocks[c.a].inv_mass + self.blocks[c.b].inv_mass;
                let k_n = inv_sum
                    + rna * rna * self.blocks[c.a].inv_inertia
                    + rnb * rnb * self.blocks[c.b].inv_inertia;

                let va = self.blocks[c.a].velocity_at(c.point);
                let vb = self.blocks[c.b].velocity_at(c.point);
                let vn = (vb - va).dot(c.normal);
                let bounce_bias = if c.init_vn < -1.9 {
                    -c.restitution * c.init_vn
                } else {
                    0.0
                };
                let pos_bias = (c.pen - slop).max(0.0) * baumgarte;
                let bias = bounce_bias.max(pos_bias);
                let d_jn = (-vn + bias) / k_n.max(1e-6);
                let jn_new = (c.jn_acc + d_jn).max(0.0);
                let apply_jn = jn_new - c.jn_acc;
                c.jn_acc = jn_new;

                let j_vec = c.normal * apply_jn;
                self.blocks[c.a].apply_impulse(-j_vec, c.point);
                self.blocks[c.b].apply_impulse(j_vec, c.point);

                // Tangential static/dynamic friction
                let tangent = Vec2::new(-c.normal.y, c.normal.x);
                let va2 = self.blocks[c.a].velocity_at(c.point);
                let vb2 = self.blocks[c.b].velocity_at(c.point);
                let vt = (vb2 - va2).dot(tangent);
                let rta = cross2(ra, tangent);
                let rtb = cross2(rb, tangent);
                let k_t = inv_sum
                    + rta * rta * self.blocks[c.a].inv_inertia
                    + rtb * rtb * self.blocks[c.b].inv_inertia;
                let d_jt = -vt / k_t.max(1e-6);
                let trial = c.jt_acc + d_jt;
                let max_s = c.mu_s * c.jn_acc;
                let max_d = c.mu_d * c.jn_acc;
                let jt_new = if trial.abs() <= max_s {
                    trial
                } else {
                    trial.clamp(-max_d, max_d)
                };
                let apply_jt = jt_new - c.jt_acc;
                c.jt_acc = jt_new;

                let jt_vec = tangent * apply_jt;
                self.blocks[c.a].apply_impulse(-jt_vec, c.point);
                self.blocks[c.b].apply_impulse(jt_vec, c.point);
            }
        }

        // 4. Direct positional projection (prevents heavy blocks sinking into lower blocks)
        for _ in 0..POSITION_ITERATIONS {
            for i in 0..n {
                let b = &mut self.blocks[i];
                if b.destroyed || !b.awake {
                    continue;
                }
                let mut max_pen = 0.0_f32;
                for c in b.world_corners() {
                    if c.y < 0.0 {
                        max_pen = max_pen.max(-c.y);
                    }
                }
                if max_pen > 0.002 {
                    b.pos.y += (max_pen - 0.002) * 0.55;
                }
            }
            let mut last_pair = (usize::MAX, usize::MAX);
            for c in &pair_contacts {
                // Once per pair, not once per contact point (two-point manifolds used to be
                // projected twice, pumping resting stacks).
                if (c.a, c.b) == last_pair {
                    continue;
                }
                last_pair = (c.a, c.b);
                if let Some(m) = sat_obb_obb_manifold(&self.blocks[c.a], &self.blocks[c.b]) {
                    let max_p = m.pens[..m.count].iter().copied().fold(0.0_f32, f32::max);
                    if max_p > 0.004 {
                        let inv_ma = self.blocks[c.a].inv_mass;
                        let inv_mb = self.blocks[c.b].inv_mass;
                        let corr = (max_p - 0.004) * 0.42 / (inv_ma + inv_mb);
                        self.blocks[c.a].pos -= m.normal * (corr * inv_ma);
                        self.blocks[c.b].pos += m.normal * (corr * inv_mb);
                    }
                }
            }
        }

        // 5. Structural impact & crushing damage based on material properties & impulse!
        for c in &ground_contacts {
            let impact = -c.init_vn;
            if impact > 3.6 {
                let material = self.blocks[c.body].material;
                if self.blocks[c.body].fracture_grace > 0.0 {
                    continue;
                }
                let dmg = (impact - 3.3) * 6.0 * material.props().impact_dmg_mult;
                self.damage_block(c.body, dmg, DamageSource::BlockImpact);
                if impact > 4.8 {
                    self.activity_timer = 0.0;
                    self.event_timer = 0.0;
                    self.events.push(SiegeEvent::BlockImpact {
                        pos: c.point,
                        intensity: (impact / 11.0).clamp(0.2, 0.9),
                        material,
                    });
                }
            }
        }

        for c in &pair_contacts {
            let impact = -c.init_vn;
            let force_equiv = c.jn_acc / dt.max(1e-4);
            let ma = self.blocks[c.a].mass;
            let mb = self.blocks[c.b].mass;
            let pa = self.blocks[c.a].material.props();
            let pb = self.blocks[c.b].material.props();

            // Kinetic smash damage (heavier colliding body deals proportionally more damage to lighter body!)
            if impact > 2.3 {
                let eff_mass = (ma * mb) / (ma + mb);
                let base_dmg = (impact - 2.1) * (3.6 + eff_mass * 2.1);
                let ratio_to_a = (mb / (ma + mb) * 1.45).clamp(0.45, 1.55);
                let ratio_to_b = (ma / (ma + mb) * 1.45).clamp(0.45, 1.55);
                self.damage_block(
                    c.a,
                    base_dmg * ratio_to_a * pa.impact_dmg_mult,
                    DamageSource::BlockImpact,
                );
                self.damage_block(
                    c.b,
                    base_dmg * ratio_to_b * pb.impact_dmg_mult,
                    DamageSource::BlockImpact,
                );

                if impact > 3.4 {
                    self.activity_timer = 0.0;
                    self.event_timer = 0.0;
                    let mat = if pb.impact_dmg_mult >= pa.impact_dmg_mult {
                        self.blocks[c.b].material
                    } else {
                        self.blocks[c.a].material
                    };
                    self.events.push(SiegeEvent::BlockImpact {
                        pos: c.point,
                        intensity: (impact / 10.0).clamp(0.22, 0.95),
                        material: mat,
                    });
                }
            } else if impact > 0.75 {
                // Crushing overload (e.g. heavy Fruitcake Stone slamming onto an Ice pillar!)
                let crush_a = force_equiv - pa.crush_threshold * 14.0;
                if crush_a > 0.0 {
                    self.damage_block(
                        c.a,
                        crush_a * dt * 0.45 * pa.impact_dmg_mult,
                        DamageSource::Crush,
                    );
                }
                let crush_b = force_equiv - pb.crush_threshold * 14.0;
                if crush_b > 0.0 {
                    self.damage_block(
                        c.b,
                        crush_b * dt * 0.45 * pb.impact_dmg_mult,
                        DamageSource::Crush,
                    );
                }
            }
        }
    }

    fn integrate_positions(&mut self, dt: f32) {
        for b in &mut self.blocks {
            if b.destroyed || !b.awake {
                continue;
            }
            b.pos += b.vel * dt;
            b.angle += b.ang_vel * dt;
        }
        for e in &mut self.elves {
            if !e.awake {
                continue;
            }
            e.pos += e.vel * dt;
            e.angle += e.ang_vel * dt;
        }
    }

    fn update_sleep_states(&mut self, dt: f32) {
        for b in &mut self.blocks {
            if b.destroyed || !b.awake || b.fuse_timer.is_some() {
                continue;
            }
            if b.vel.length_squared() < 0.012 && b.ang_vel.abs() < 0.06 {
                b.sleep_timer += dt;
                if b.sleep_timer > 0.65 {
                    b.go_to_sleep();
                }
            } else if b.vel.length_squared() < 0.05 && b.ang_vel.abs() < 0.25 {
                // Micro-rocking (a pillar chattering on its two contact points) only drains the
                // timer slowly instead of resetting it, so jittering stacks still fall asleep
                // rather than creeping across ice for half a minute.
                b.sleep_timer = (b.sleep_timer - dt * 0.5).max(0.0);
            } else {
                b.sleep_timer = 0.0;
            }
        }
        for e in &mut self.elves {
            if !e.awake {
                continue;
            }
            // Only sleep when grounded and nearly motionless. Living elves must be on their feet
            // (inside the balance zone): one lying down is either getting up or pinned.
            let can_sleep = e.knocked || e.angle.abs() < ELF_LYING_ANGLE;
            if can_sleep && e.grounded && e.vel.length_squared() < 0.016 && e.ang_vel.abs() < 0.09 {
                e.sleep_timer += dt;
                if e.sleep_timer > 0.58 {
                    e.go_to_sleep();
                }
            } else {
                e.sleep_timer = 0.0;
            }
        }
    }

    fn detonate_projectile(&mut self, proj: &mut Projectile, at: Vec2, blast: BlastSpec) {
        proj.active = false;
        self.pending_blasts.push(PendingBlast {
            pos: at,
            spec: blast,
            keg: false,
        });
    }

    fn resolve_projectile_collisions(&mut self, proj: &mut Projectile, micro_dt: f32) {
        let spec = proj.spec();
        let src = DamageSource::Projectile(proj.ammo);

        // 1. Projectile vs Snow Ground (`y = 0.0`)
        if proj.pos.y < proj.radius {
            let impact_vy = -proj.vel.y;
            proj.pos.y = proj.radius;
            if !proj.impacted {
                self.note_first_impact(proj.pos);
            }
            proj.impacted = true;
            if let Some(blast) = spec.blast {
                // Any touchdown sets a bomb off — no silent duds from slow or grazing landings.
                self.detonate_projectile(proj, proj.pos, blast);
                return;
            }
            if spec.ignores_bounce {
                // Heavy icicles bury themselves in the snow.
                proj.vel = Vec2::new(proj.vel.x * 0.2, 0.0);
                proj.ang_vel = 0.0;
            } else if impact_vy > 1.4 {
                proj.vel.y = impact_vy * 0.28;
                proj.vel.x *= 0.78;
                proj.ang_vel = -proj.vel.x / proj.radius;
            } else {
                proj.vel.y = 0.0;
                proj.vel.x *= (-GROUND_ROLL_DECAY * micro_dt).exp();
                proj.ang_vel = -proj.vel.x / proj.radius;
            }
        }

        // 2. Projectile vs Fort Blocks (material restitution, spin friction, shatter energy loss)
        let mut wake_centers: Vec<Vec2> = Vec::new();
        for idx in 0..self.blocks.len() {
            if self.blocks[idx].destroyed {
                continue;
            }
            // Shards born from this very impact are not a second obstacle.
            if self.blocks[idx].is_shard && self.blocks[idx].fracture_grace > 0.0 {
                continue;
            }
            let Some((normal, pen, contact)) =
                circle_vs_obb(proj.pos, proj.radius, &self.blocks[idx])
            else {
                continue;
            };
            if !proj.impacted {
                self.note_first_impact(contact);
            }
            proj.impacted = true;
            self.blocks[idx].wake();
            wake_centers.push(self.blocks[idx].pos);

            if let Some(blast) = spec.blast {
                self.detonate_projectile(proj, contact, blast);
                break;
            }

            let material = self.blocks[idx].material;
            let props = material.props();
            let rel_v = self.blocks[idx].velocity_at(contact) - proj.vel;
            let vn = rel_v.dot(normal);
            if vn >= 0.0 {
                continue;
            }
            let hit_speed = -vn;
            if let Some((anchor, _)) = self.blocks[idx].hung_from
                && hit_speed * proj.mass >= HUNG_SNAP_MOMENTUM
            {
                // A solid hit on the weight itself tears it off its rope (the rope goes too).
                self.blocks[idx].release();
                self.activity_timer = 0.0;
                self.event_timer = 0.0;
                if let Some(a) = self.blocks.get_mut(anchor)
                    && a.pinned
                    && !a.is_static()
                    && a.half.x <= 0.16
                {
                    a.hp = 0.0;
                }
            }
            let mass_scale = (proj.mass / proj.base_mass).clamp(0.55, 1.0);
            let dmg = hit_speed
                * spec.block_dmg_per_mps
                * mass_scale
                * spec.vs_material[material.index()];
            let breakable = !material.is_static() && material != BlockMaterial::OrnamentKeg;
            let will_shatter = breakable && self.blocks[idx].hp - dmg <= 0.0;
            self.damage_block(idx, dmg, src);

            let b = &mut self.blocks[idx];
            let inv_sum = proj.inv_mass + b.inv_mass;
            let rb = contact - b.pos;
            let rnb = cross2(rb, normal);
            let denom = inv_sum + rnb * rnb * b.inv_inertia;

            if will_shatter {
                // The block breaks. It takes the (inelastic) shove so its shards fly, and the
                // projectile ploughs on with only a fraction of its speed: most of a snowball's
                // momentum dies here, only the Icicle keeps going.
                let jn = -vn / denom.max(1e-5) * SHATTER_SHOVE;
                b.apply_impulse(normal * jn, contact);
                let keep = if self.blocks[idx].is_shard {
                    // Rubble is cheap to plough through and does not use up a pierce.
                    spec.shatter_keep.max(0.8)
                } else if proj.pierce_left > 0 {
                    proj.pierce_left -= 1;
                    spec.shatter_keep
                } else {
                    spec.shatter_keep.min(0.25)
                };
                proj.vel *= keep;
                proj.ang_vel *= keep;
            } else {
                proj.pos -= normal * (pen * proj.inv_mass / inv_sum);
                b.pos += normal * (pen * b.inv_mass / inv_sum);

                // Material-driven bounce: Marshmallow bounces snowballs hard (but not icicles).
                let restitution = if spec.ignores_bounce {
                    spec.min_restitution
                } else {
                    props.restitution.max(spec.min_restitution)
                };
                let jn = -(1.0 + restitution) * vn / denom.max(1e-5);
                let j_vec = normal * jn;
                proj.vel -= j_vec * proj.inv_mass;
                b.apply_impulse(j_vec, contact);

                // Tangential friction + spin coupling between spinning snowball and block surface!
                let tangent = Vec2::new(-normal.y, normal.x);
                let proj_surf_v = proj.vel + tangent * (proj.ang_vel * proj.radius);
                let vt = (b.velocity_at(contact) - proj_surf_v).dot(tangent);
                let rtb = cross2(rb, tangent);
                let t_denom = inv_sum
                    + rtb * rtb * b.inv_inertia
                    + proj.radius * proj.radius * proj.inv_inertia;
                let mu = props.dynamic_friction;
                let jt = (-vt / t_denom.max(1e-5)).clamp(-mu * jn, mu * jn);
                let jt_vec = tangent * jt;
                proj.vel -= jt_vec * proj.inv_mass;
                proj.ang_vel -= jt * proj.radius * proj.inv_inertia;
                b.apply_impulse(jt_vec, contact);
            }

            // Snow sheds on hard non-marshmallow hits
            if material != BlockMaterial::Marshmallow {
                proj.shed_snow(hit_speed);
            }
            if hit_speed > 1.6 {
                self.activity_timer = 0.0;
                self.event_timer = 0.0;
                self.events.push(SiegeEvent::BlockImpact {
                    pos: contact,
                    intensity: (hit_speed / 12.0).clamp(0.24, 1.0),
                    material,
                });
            }
        }

        // 3. Projectile vs Garrison Elves (true capsule contact with head/foot torque!)
        if proj.active {
            for elf_id in 0..self.elves.len() {
                let e = &self.elves[elf_id];
                let (foot, head) = e.capsule_endpoints();
                let cp = closest_point_on_segment(proj.pos, foot, head);
                let diff = cp - proj.pos;
                let min_d = proj.radius + e.radius;
                let dist_sq = diff.length_squared();
                if dist_sq >= min_d * min_d || dist_sq < 1e-6 {
                    continue;
                }
                let dist = dist_sq.sqrt();
                let normal = diff / dist;
                let pen = min_d - dist;
                let contact = cp - normal * e.radius;

                if !proj.impacted {
                    self.note_first_impact(contact);
                }
                proj.impacted = true;
                wake_centers.push(contact);

                if let Some(blast) = spec.blast {
                    self.detonate_projectile(proj, contact, blast);
                    break;
                }

                let e = &mut self.elves[elf_id];
                e.wake();
                // Share the overlap by mass so a resting snowball cannot teleport an elf.
                let w_elf = ELF_INV_MASS / (ELF_INV_MASS + proj.inv_mass);
                e.pos += normal * (pen * w_elf);
                proj.pos -= normal * (pen * (1.0 - w_elf));

                // Only an approaching contact transfers momentum or hurts: a ball drifting
                // alongside, or one the elf is leaning on, does nothing.
                let rel_v = e.velocity_at(contact) - proj.vel;
                let vn = rel_v.dot(normal);
                if vn >= 0.0 {
                    continue;
                }
                let hit_speed = -vn;
                e.last_hit = Some((src, 0.0));
                let re = contact - e.pos;
                let rne = cross2(re, normal);
                let denom = proj.inv_mass + ELF_INV_MASS + rne * rne * ELF_INV_INERTIA;
                let jn = 1.25 * hit_speed / denom.max(1e-5);
                e.apply_impulse(normal * jn + Vec2::new(0.0, 0.08 * jn), contact);
                proj.vel -= normal * (jn * proj.inv_mass);

                // Damage once per contact, scaled by the real approach speed (headshots bonus).
                let already = proj.recent_elf_hits.iter().any(|h| h.0 == elf_id);
                if hit_speed >= MIN_ELF_HIT_SPEED && !already {
                    proj.recent_elf_hits.push((elf_id, 0.30));
                    let head_bias = (contact.y - e.pos.y).max(0.0);
                    let mass_scale = (proj.mass / proj.base_mass).clamp(0.55, 1.0);
                    let dmg =
                        hit_speed * spec.elf_dmg_per_mps * mass_scale * (1.0 + head_bias * 0.6);
                    self.damage_elf(elf_id, dmg, src);
                }
            }
        }

        for c in wake_centers {
            self.wake_region(c, 3.2);
        }
        if proj.active
            && proj.impacted
            && !proj.ability_used
            && !proj.is_fragment
            && matches!(spec.ability, Ability::Split { .. })
        {
            proj.ability_used = true;
            proj.burst_pending = true;
        }
    }

    /// True when a moving, awake block touches (or has just stopped supporting) a sleeping elf.
    fn block_disturbs_elf(&self, elf_idx: usize) -> bool {
        let (emin, emax) = self.elves[elf_idx].capsule_aabb(0.05);
        self.blocks.iter().any(|b| {
            if b.destroyed || !b.is_moving() {
                return false;
            }
            let (bmin, bmax) = b.aabb();
            bmax.x >= emin.x && bmin.x <= emax.x && bmax.y >= emin.y && bmin.y <= emax.y
        })
    }

    fn resolve_elf_collisions(&mut self, dt: f32) {
        let elf_count = self.elves.len();
        let mut dmg_queue: Vec<(usize, f32, DamageSource)> = Vec::new();
        let mut wobble_events: Vec<(usize, Vec2)> = Vec::new();

        for i in 0..elf_count {
            if !self.elves[i].awake {
                // Sleeping elves are not simulated, but anything moving against them (a falling
                // block, a support sliding away) wakes them so nothing passes through or floats.
                if self.block_disturbs_elf(i) {
                    self.elves[i].wake();
                } else {
                    continue;
                }
            }
            self.elves[i].grounded = false;
            self.elves[i].pinned = false;
            let mut up_support_j = 0.0_f32;
            let mut down_crush_j = 0.0_f32;
            // Total mass of the blocks resting on top of this elf (light rubble does not pin).
            let mut pin_mass = 0.0_f32;
            let mut on_snow = false;

            // 1. 2-Point Capsule (foot & head spheres) vs Snow Ground (`y = 0.0`)
            // Solving both endpoints makes toppled elves tumble & settle flat on their backs/bellies!
            for end_idx in 0..2 {
                let (foot, head) = self.elves[i].capsule_endpoints();
                let center = if end_idx == 0 { foot } else { head };
                let erad = self.elves[i].radius;
                if center.y >= erad + 0.002 {
                    continue;
                }
                let pen = (erad - center.y).max(0.0);
                if pen > 0.001 {
                    self.elves[i].pos.y += pen * 0.82;
                }
                let contact = Vec2::new(center.x, 0.0);
                let r = contact - self.elves[i].pos;
                let rn = cross2(r, Vec2::Y);
                let k_n = ELF_INV_MASS + rn * rn * ELF_INV_INERTIA;
                let v_pt = self.elves[i].velocity_at(contact);
                let vn = v_pt.y;
                if end_idx == 0 || self.elves[i].angle.abs() > 0.9 {
                    self.elves[i].grounded = true;
                }
                on_snow = true;

                if vn < 0.0 {
                    let impact = -vn;
                    let rest = if impact > 1.8 { 0.24 } else { 0.0 };
                    let jn = -(1.0 + rest) * vn / k_n.max(1e-5);
                    self.elves[i].apply_impulse(Vec2::new(0.0, jn), contact);
                    up_support_j += jn;

                    // Tangential Coulomb friction on snow floor creates authentic tumbling!
                    let v_after = self.elves[i].velocity_at(contact);
                    let rt = cross2(r, Vec2::X);
                    let k_t = ELF_INV_MASS + rt * rt * ELF_INV_INERTIA;
                    let mu = if self.elves[i].knocked { 0.52 } else { 0.68 };
                    let jt = (-v_after.x / k_t.max(1e-5)).clamp(-mu * jn, mu * jn);
                    self.elves[i].apply_impulse(Vec2::new(jt, 0.0), contact);

                    // Fall damage: once per landing (cooldown), scaled by the impact speed;
                    // landing on your head hurts more.
                    let head_mult = if end_idx == 1 { 1.35 } else { 1.0 };
                    if impact > SAFE_LANDING_SPEED {
                        let fall_dmg =
                            (impact - FALL_DMG_BASE_SPEED) * FALL_DMG_PER_MPS * head_mult;
                        dmg_queue.push((i, fall_dmg, DamageSource::Fall));
                    }
                }
            }

            // 2. 3-Point Capsule (foot, torso, head) vs Fort OBB Blocks with real rotational torque!
            for b_idx in 0..self.blocks.len() {
                if self.blocks[b_idx].destroyed {
                    continue;
                }
                let erad = self.elves[i].radius;
                let (foot, head) = self.elves[i].capsule_endpoints();
                let mid = self.elves[i].pos;
                let samples = [foot, mid, head];
                {
                    // Cheap reject (the capsule's bounding circle against the block's).
                    let b = &self.blocks[b_idx];
                    let reach = b.half.x + b.half.y + erad + 0.45;
                    if (b.pos - mid).length_squared() > reach * reach {
                        continue;
                    }
                }
                let mut counted_pin = false;

                for (s_idx, &sample_center) in samples.iter().enumerate() {
                    // A thin skin around the capsule counts as touching, so an elf resting
                    // exactly on a surface is reliably "grounded" (and can fall asleep).
                    let Some((normal, skin_pen, contact)) =
                        circle_vs_obb(sample_center, erad + ELF_SKIN, &self.blocks[b_idx])
                    else {
                        continue;
                    };
                    let pen = skin_pen - ELF_SKIN;
                    // `normal` points from elf sphere -> block
                    if self.elves[i].knocked
                        && on_snow
                        && (normal.y > 0.5
                            || (self.elves[i].vel.length_squared() < 1.0
                                && self.elves[i].angle.sin().abs() > 0.8))
                    {
                        // Rubble settles over a knocked-out elf lying flat on the snow instead
                        // of see-sawing on it (or being squeezed back out of it) for ever:
                        // buried, not a fulcrum.
                        continue;
                    }
                    if pen > 0.0 {
                        let mut push = normal * (pen * 0.78);
                        if on_snow && push.y > 0.0 {
                            // Never push an elf lying on the snow into the ground: the block
                            // gives way instead (if it can move).
                            let b = &mut self.blocks[b_idx];
                            if b.awake && !b.is_frozen() {
                                b.pos.y += push.y;
                            }
                            push.y = 0.0;
                        }
                        self.elves[i].pos -= push;
                    }

                    if -normal.y > 0.55 {
                        self.elves[i].grounded = true;
                    } else if normal.y > 0.5 && !counted_pin {
                        counted_pin = true;
                        pin_mass += self.blocks[b_idx].mass;
                    }

                    let v_elf = self.elves[i].velocity_at(contact);
                    let v_blk = self.blocks[b_idx].velocity_at(contact);
                    let rel_v = v_blk - v_elf;
                    let vn = rel_v.dot(normal);

                    if vn < 0.0 {
                        let impact = -vn;
                        let props = self.blocks[b_idx].material.props();
                        let re = contact - self.elves[i].pos;
                        let rb = contact - self.blocks[b_idx].pos;
                        let rne = cross2(re, normal);
                        let rnb = cross2(rb, normal);
                        let blk_awake = self.blocks[b_idx].awake;
                        let blk_inv_m = if blk_awake {
                            self.blocks[b_idx].inv_mass
                        } else {
                            0.0
                        };
                        let blk_inv_i = if blk_awake {
                            self.blocks[b_idx].inv_inertia
                        } else {
                            0.0
                        };
                        // An elf lying on the snow under a block cannot give way: the block
                        // lands on it as on solid ground (and squeezes it, see "Crush" below).
                        let braced = on_snow && normal.y > 0.5 && blk_awake;
                        let (elf_inv_m, elf_inv_i) = if braced {
                            (0.0, 0.0)
                        } else {
                            (ELF_INV_MASS, ELF_INV_INERTIA)
                        };
                        let denom =
                            elf_inv_m + rne * rne * elf_inv_i + blk_inv_m + rnb * rnb * blk_inv_i;
                        let rest = if impact > 1.9 {
                            (props.restitution * 0.55).max(0.14)
                        } else {
                            0.0
                        };
                        let jn = -(1.0 + rest) * vn / denom.max(1e-5);
                        let j_vec = normal * jn;

                        if braced {
                            self.blocks[b_idx].apply_impulse(j_vec, contact);
                            up_support_j += jn;
                        } else {
                            self.elves[i].apply_impulse(-j_vec, contact);
                            if blk_awake {
                                self.blocks[b_idx].apply_impulse(j_vec * 0.45, contact);
                            }
                        }

                        if -normal.y > 0.55 {
                            up_support_j += jn;
                        } else if normal.y > 0.55 {
                            down_crush_j += jn;
                        }

                        // Tangential friction (slide dramatically on tilted ice, grip gingerbread!)
                        let tangent = Vec2::new(-normal.y, normal.x);
                        let vt = (self.blocks[b_idx].velocity_at(contact)
                            - self.elves[i].velocity_at(contact))
                        .dot(tangent);
                        let rte = cross2(re, tangent);
                        let rtb = cross2(rb, tangent);
                        let t_denom = ELF_INV_MASS
                            + rte * rte * ELF_INV_INERTIA
                            + blk_inv_m
                            + rtb * rtb * blk_inv_i;
                        let jt = (-vt / t_denom.max(1e-5))
                            .clamp(-props.dynamic_friction * jn, props.dynamic_friction * jn);
                        let jt_vec = tangent * jt;
                        let standing_foot = s_idx == 0
                            && -normal.y > 0.85
                            && !self.elves[i].knocked
                            && self.elves[i].angle.abs() < 0.45
                            && vt.abs() < 1.2;
                        if standing_foot {
                            // Flat boots resist gentle floor micro-jitter without pitching forward
                            self.elves[i].vel -= jt_vec * ELF_INV_MASS;
                        } else {
                            self.elves[i].apply_impulse(-jt_vec, contact);
                        }
                        if blk_awake {
                            self.blocks[b_idx].apply_impulse(jt_vec * 0.35, contact);
                        }

                        // Slam damage scaled by the closing speed, block mass and material.
                        // A block hitting the elf is a BlockImpact; the elf landing on a block
                        // that is (nearly) at rest is a Fall.
                        if impact > BLOCK_HIT_MIN_SPEED {
                            let mat_mult =
                                if self.blocks[b_idx].material == BlockMaterial::Marshmallow {
                                    0.32
                                } else {
                                    1.0
                                };
                            let head_mult = if s_idx == 2 { 1.25 } else { 1.0 };
                            let blk_speed = v_blk.length();
                            if blk_speed > 1.0 {
                                let mass_factor = self.blocks[b_idx].mass.sqrt().clamp(0.4, 2.35);
                                let dmg = (impact - BLOCK_HIT_MIN_SPEED + 0.3)
                                    * BLOCK_HIT_DMG_PER_MPS
                                    * mass_factor
                                    * mat_mult
                                    * head_mult;
                                dmg_queue.push((i, dmg, DamageSource::BlockImpact));
                            } else if impact > SAFE_LANDING_SPEED {
                                let dmg = (impact - FALL_DMG_BASE_SPEED)
                                    * FALL_DMG_PER_MPS
                                    * mat_mult
                                    * head_mult;
                                dmg_queue.push((i, dmg, DamageSource::Fall));
                            }
                        }
                    }
                }
            }

            // Whatever the blocks did, no part of the elf ends up under the snow.
            {
                let (foot, head) = self.elves[i].capsule_endpoints();
                let erad = self.elves[i].radius;
                let low = foot.y.min(head.y);
                if low < erad {
                    self.elves[i].pos.y += erad - low;
                    if self.elves[i].vel.y < 0.0 && low < erad - 0.02 {
                        self.elves[i].vel.y = 0.0;
                    }
                }
            }

            // 3. Crush: a heavy load pressing down while the elf is trapped on a support.
            // Integrated over time, so a brief squeeze hurts a little and a slab kills in ~0.5 s.
            self.elves[i].pinned = pin_mass >= PIN_MIN_MASS;
            let pinch_force = up_support_j.min(down_crush_j) / dt.max(1e-5);
            if pinch_force > 60.0 && !self.elves[i].knocked {
                let rate = 40.0 * (pinch_force / 60.0).min(3.0);
                dmg_queue.push((i, rate * dt, DamageSource::Crush));
            }

            // 4. Comic wobble notification
            if !self.elves[i].knocked
                && !self.elves[i].wobbled_notified
                && self.elves[i].angle.abs() > 0.38
            {
                self.elves[i].wobbled_notified = true;
                wobble_events.push((i, self.elves[i].pos));
            }
        }

        // 5. Elf-vs-Elf Capsule Bowling Collisions (with real rotational impulse!)
        for i in 0..elf_count {
            for j in (i + 1)..elf_count {
                if !self.elves[i].awake && !self.elves[j].awake {
                    continue;
                }
                let (a0, a1) = self.elves[i].capsule_endpoints();
                let (b0, b1) = self.elves[j].capsule_endpoints();
                let (pa, pb) = closest_points_segments(a0, a1, b0, b1);
                let diff = pb - pa;
                let min_d = self.elves[i].radius + self.elves[j].radius;
                let dist_sq = diff.length_squared();
                if dist_sq >= min_d * min_d || dist_sq < 1e-6 {
                    continue;
                }
                let dist = dist_sq.sqrt();
                let normal = diff / dist;
                let pen = (min_d - dist) * 0.5;
                let contact = (pa + pb) * 0.5;

                self.elves[i].wake();
                self.elves[j].wake();
                self.elves[i].pos -= normal * pen;
                self.elves[j].pos += normal * pen;

                let rel_v = self.elves[j].velocity_at(contact) - self.elves[i].velocity_at(contact);
                let vn = rel_v.dot(normal);
                if vn < 0.0 {
                    let ra = contact - self.elves[i].pos;
                    let rb = contact - self.elves[j].pos;
                    let rna = cross2(ra, normal);
                    let rnb = cross2(rb, normal);
                    let denom = 2.0 * ELF_INV_MASS + (rna * rna + rnb * rnb) * ELF_INV_INERTIA;
                    let jn = -(1.0 + 0.38) * vn / denom.max(1e-5);
                    let j_vec = normal * jn;
                    self.elves[i].apply_impulse(-j_vec, contact);
                    self.elves[j].apply_impulse(j_vec, contact);

                    if -vn > 3.0 {
                        let dmg = (-vn - 2.6) * 9.5;
                        dmg_queue.push((i, dmg * 0.65, DamageSource::ElfCollision));
                        dmg_queue.push((j, dmg, DamageSource::ElfCollision));
                    }
                }
            }
        }

        // Elves shoving each other apart must not end up under the snow either.
        for e in self.elves.iter_mut().filter(|e| e.awake) {
            let (foot, head) = e.capsule_endpoints();
            let low = foot.y.min(head.y);
            if low < e.radius {
                e.pos.y += e.radius - low;
            }
        }

        for (elf_id, pos) in wobble_events {
            self.events.push(SiegeEvent::ElfWobbled { elf_id, pos });
        }
        for (elf_id, dmg, src) in dmg_queue {
            self.damage_elf(elf_id, dmg, src);
        }
    }

    /// Hung blocks drop [`HUNG_RELEASE_DELAY`] after their anchor is destroyed or knocked out of
    /// place (the beat lets whatever broke the anchor get out of the way first).
    fn release_unanchored_blocks(&mut self, dt: f32) {
        for i in 0..self.blocks.len() {
            let Some((anchor, home)) = self.blocks[i].hung_from else {
                continue;
            };
            if self.blocks[i].destroyed {
                continue;
            }
            if let Some(t) = self.blocks[i].release_in {
                let t = t - dt;
                if t > 0.0 {
                    self.blocks[i].release_in = Some(t);
                    self.activity_timer = 0.0;
                    self.event_timer = 0.0;
                    continue;
                }
                self.blocks[i].release_in = None;
                self.blocks[i].release();
                self.activity_timer = 0.0;
                self.event_timer = 0.0;
                let (pos, half_x) = (self.blocks[i].pos, self.blocks[i].half.x);
                self.wake_above(pos.x, pos.y, half_x);
                continue;
            }
            let lost = self.blocks.get(anchor).is_none_or(|a| {
                a.destroyed || a.pos.distance_squared(home) > ANCHOR_SLACK * ANCHOR_SLACK
            });
            if lost {
                self.blocks[i].release_in = Some(HUNG_RELEASE_DELAY);
                self.activity_timer = 0.0;
                self.event_timer = 0.0;
            }
        }
    }

    fn cleanup_destroyed_blocks(&mut self) {
        let mut newly_broken: Vec<(usize, Vec2, Vec2, Vec2, f32, f32, BlockMaterial, bool)> =
            Vec::new();
        let mut broken_points = 0u32;

        for (idx, b) in self.blocks.iter_mut().enumerate() {
            if b.destroyed || b.hp > 0.0 || b.is_static() {
                continue;
            }
            // Ornament Kegs arm a brief sizzling fuse for cascading chain reactions!
            if b.material == BlockMaterial::OrnamentKeg {
                if b.fuse_timer.is_none() {
                    b.fuse_timer = Some(KEG_FUSE_TIME);
                    b.wake();
                    self.events.push(SiegeEvent::KegPrimed { pos: b.pos });
                }
                continue;
            }

            b.destroyed = true;
            let props = b.material.props();
            let pts = if b.is_shard {
                props.break_score / 3
            } else {
                props.break_score
            };
            broken_points += pts;
            newly_broken.push((
                idx, b.pos, b.half, b.vel, b.angle, b.ang_vel, b.material, b.is_shard,
            ));
        }

        if !newly_broken.is_empty() {
            self.shot.blocks_broken += newly_broken.len() as u32;
            self.activity_timer = 0.0;
            self.event_timer = 0.0;
            self.add_score(broken_points, None);
        }

        let active_count = self.blocks.iter().filter(|b| !b.destroyed).count();
        let mut spawned_shards = 0usize;

        for (_, pos, half, vel, angle, ang_vel, mat, is_shard) in newly_broken {
            let props = mat.props();
            let long_dim = (half.x * 2.0).max(half.y * 2.0);
            let can_fracture = !is_shard
                && props.fracturable
                && long_dim >= 0.92
                && (active_count + spawned_shards + 2 <= MAX_ACTIVE_BLOCKS);

            self.events.push(SiegeEvent::BlockBroken {
                pos,
                material: mat,
                fractured: can_fracture,
            });

            if can_fracture {
                let (s, c) = angle.sin_cos();
                let ax = Vec2::new(c, s);
                let ay = Vec2::new(-s, c);
                let split_x = half.x >= half.y;
                let (shard_half, offset_axis, offset_dist) = if split_x {
                    (
                        Vec2::new((half.x * 0.5 - 0.025).max(0.14), half.y),
                        ax,
                        half.x * 0.5,
                    )
                } else {
                    (
                        Vec2::new(half.x, (half.y * 0.5 - 0.025).max(0.14)),
                        ay,
                        half.y * 0.5,
                    )
                };

                let shard_w = shard_half.x * 2.0;
                let shard_h = shard_half.y * 2.0;
                let area = (shard_w * shard_h).max(0.08);
                let mass = (area * props.density).clamp(0.32, 4.0);
                let inertia = mass * (shard_w * shard_w + shard_h * shard_h) / 12.0;
                let shard_hp = (props.base_hp * 0.36).max(10.0);

                for sign in [-1.0_f32, 1.0_f32] {
                    let offset = offset_axis * (sign * offset_dist);
                    let centroid = pos + offset;
                    let tang_v = Vec2::new(-ang_vel * offset.y, ang_vel * offset.x);
                    let split_kick = if split_x {
                        offset_axis * (sign * 0.85) + Vec2::new(0.0, 0.55)
                    } else {
                        Vec2::new(sign * 0.55, if sign > 0.0 { 1.15 } else { 0.35 })
                    };
                    let id = self.next_block_id;
                    self.next_block_id += 1;
                    self.blocks.push(BlockBody {
                        id,
                        pos: centroid,
                        vel: vel + tang_v + split_kick,
                        angle,
                        ang_vel: ang_vel + sign * self.rng.range_f32(1.2, 3.0),
                        half: shard_half,
                        material: mat,
                        mass,
                        inv_mass: 1.0 / mass,
                        inv_inertia: 1.0 / inertia.max(0.015),
                        hp: shard_hp,
                        max_hp: shard_hp,
                        destroyed: false,
                        awake: true,
                        sleep_timer: 0.0,
                        is_shard: true,
                        fracture_grace: 0.14,
                        fuse_timer: None,
                        pinned: false,
                        hung_from: None,
                        rest_pose: (centroid, angle),
                        release_in: None,
                        gimmick: false,
                        home: centroid,
                        motion_ref: (centroid, 0.0),
                    });
                    spawned_shards += 1;
                }
            }

            self.wake_above(pos.x, pos.y, half.x);
            self.wake_region(pos, 2.6);
        }
    }

    /// Free flight of a projectile of `spec`/`radius` from `pos` with `vel` under the latched wind,
    /// using the very same integrator and substep as the live sim, up to its first contact with a
    /// block, an elf or the snow (as the fort stands right now).
    fn trace_free_flight(
        &self,
        mut pos: Vec2,
        mut vel: Vec2,
        spec: &AmmoSpec,
        radius: f32,
    ) -> FlightPrediction {
        let right_oob = self.fort_max_x + 14.0;
        let mut points = vec![pos];
        let mut impact = None;
        let mut hits_fort = false;
        let mut t = 0.0_f32;
        let max_substeps = (9.0 / SUB_DT) as usize;

        'flight: for i in 1..=max_substeps {
            ballistic_advance(&mut pos, &mut vel, spec, self.wind_x, SUB_DT);
            t += SUB_DT;

            if pos.y < radius {
                impact = Some(Vec2::new(pos.x, radius));
                break;
            }
            for b in &self.blocks {
                if b.destroyed {
                    continue;
                }
                let reach = radius + b.half.x + b.half.y;
                if (pos - b.pos).length_squared() > reach * reach {
                    continue;
                }
                if let Some((_, _, contact)) = circle_vs_obb(pos, radius, b) {
                    impact = Some(contact);
                    hits_fort = true;
                    break 'flight;
                }
            }
            for e in &self.elves {
                let (foot, head) = e.capsule_endpoints();
                let cp = closest_point_on_segment(pos, foot, head);
                let min_d = radius + e.radius;
                if cp.distance_squared(pos) < min_d * min_d {
                    impact = Some(cp);
                    hits_fort = true;
                    break 'flight;
                }
            }
            if pos.x > right_oob || pos.x < -16.5 {
                break;
            }
            if i % PATH_SAMPLE_SUBSTEPS == 0 {
                points.push(pos);
            }
        }
        match impact {
            Some(pt) => points.push(pt),
            None => points.push(pos),
        }
        FlightPrediction {
            points,
            impact,
            flight_time: t,
            hits_fort,
        }
    }

    /// Predict the free flight of `cmd` under the currently latched wind, using the very same
    /// integrator and substep as the live sim, up to its first contact with a block, an elf or
    /// the snow (as the fort stands right now). Abilities are not predicted.
    pub fn predict_flight(&self, cmd: LaunchCommand) -> FlightPrediction {
        let p = Projectile::from_launch(cmd);
        self.trace_free_flight(p.pos, p.vel, p.spec(), p.radius)
    }

    /// Where the aim UI may show the shot `cmd` coming down: the predicted first contact (block,
    /// elf or snow; wind-aware; abilities, bounces and piercing are NOT predicted), degraded to
    /// the fort's allowed information level. With [`FortDef::landing_spread`](crate::forts::FortDef)
    /// `== 0` the point is exact; otherwise `point` is snapped to a grid of that pitch along the
    /// flight direction's ground track and `spread` is the half-width the UI should draw (a
    /// "lands about here" tick rather than a crosshair). `None` when the shot leaves the world.
    ///
    /// This is exactly the information the honest test bot is allowed to use.
    pub fn predict_landing(&self, cmd: LaunchCommand) -> Option<LandingHint> {
        let pred = self.predict_flight(cmd);
        let mut point = pred.impact?;
        let spread = self.fort.def().landing_spread.max(0.0);
        if spread > 1e-3 {
            point.x = (point.x / spread).round() * spread;
        }
        Some(LandingHint {
            point,
            spread,
            hits_fort: pred.hits_fort,
            flight_time: pred.flight_time,
        })
    }

    /// Where the Icicle currently in flight would first strike if the player tapped Dive right
    /// now (so the UI can draw a marker under a flying icicle and the player can time the tap).
    /// `None` unless the primary projectile's unused ability is a Dive. Exact (dives are fast and
    /// nearly wind-proof); piercing beyond the first contact is not predicted.
    pub fn predict_dive_landing(&self) -> Option<DiveLanding> {
        if self.phase != SiegePhase::InFlight {
            return None;
        }
        let p = self.projectiles.iter().find(|p| p.can_use_ability())?;
        let spec = p.spec();
        let Ability::Dive {
            angle_rad,
            min_speed,
        } = spec.ability
        else {
            return None;
        };
        let vel = dive_velocity(p.vel, angle_rad, min_speed);
        let pred = self.trace_free_flight(p.pos, vel, spec, p.radius);
        Some(DiveLanding {
            point: pred.impact?,
            hits_fort: pred.hits_fort,
            time_to_impact: pred.flight_time,
        })
    }

    /// The fort's highlighted "hit this" targets that are still worth hitting: the blocks its
    /// blueprint marks as the gimmick (kegs under the gate, the spire's top drum, the cave plug,
    /// the hanging weights, the keg slide's chock, the bunker lids) that are intact and still in
    /// place. The UI may outline them; the test bot's only fort knowledge is "aim here" (with
    /// [`FortDef::gimmick_ammo`](crate::forts::FortDef) if the fort names one). Empty once the
    /// trick has been sprung.
    pub fn gimmick_targets(&self) -> Vec<GimmickTarget> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.gimmick
                    && !b.destroyed
                    && b.fuse_timer.is_none()
                    && b.pos.distance_squared(b.home) < 0.3 * 0.3
            })
            .map(|(block, b)| {
                let (min, max) = b.aabb();
                GimmickTarget {
                    block,
                    pos: b.pos,
                    half_extents: (max - min) * 0.5,
                }
            })
            .collect()
    }

    /// True while a shot is in progress but nothing meaningful is moving any more: no live
    /// projectile, no lit fuse or pending blast, and no block or living elf moving faster than a
    /// slow settle. The UI may fast-forward (or simply not hold the camera) while this is true;
    /// the sim resolves the shot by itself shortly after (see [`SiegeSim::settle_progress`]).
    /// Always false while aiming or after the level has ended.
    pub fn is_quiet(&self) -> bool {
        matches!(self.phase, SiegePhase::InFlight | SiegePhase::Settling)
            && !self.projectile_live()
            && self.is_calm()
    }

    /// How close the current shot is to resolving, in `[0, 1]`: 0 while anything is still
    /// happening, rising to 1 over the final quiet period just before
    /// [`SiegeEvent::ShotResolved`]. 0 outside a shot.
    pub fn settle_progress(&self) -> f32 {
        if !matches!(self.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            return 0.0;
        }
        (self.quiet_timer / SETTLE_QUIET_TIME).clamp(0.0, 1.0)
    }

    /// A projectile is still doing something (flying, bouncing, rolling fast).
    fn projectile_live(&self) -> bool {
        self.projectiles.iter().any(|p| {
            // A bomb is live until it has gone off; anything else stops mattering once it has
            // hit something and slowed to a crawl (it is then merely rolling to a halt).
            p.active
                && !p.resting
                && (p.spec().blast.is_some()
                    || !p.impacted
                    || p.vel.length_squared() >= HARMLESS_SPEED * HARMLESS_SPEED)
        })
    }

    /// The aim guide for `cmd`: the predicted flight truncated to the fort's `preview_fraction`
    /// (the full arc including the impact point on fort 1, roughly 60% of it later).
    pub fn preview_path(&self, cmd: LaunchCommand) -> Vec<Vec2> {
        let mut pred = self.predict_flight(cmd);
        let frac = self.fort.def().preview_fraction.clamp(0.05, 1.0);
        if frac < 0.999 {
            let keep = ((pred.points.len() as f32) * frac).ceil() as usize;
            pred.points.truncate(keep.max(2));
        }
        pred.points
    }
}

#[inline]
fn wrap_pi(a: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut x = a % two_pi;
    if x > std::f32::consts::PI {
        x -= two_pi;
    } else if x <= -std::f32::consts::PI {
        x += two_pi;
    }
    x
}

#[inline]
fn cross2(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

#[inline]
fn closest_point_on_segment(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < 1e-8 {
        a
    } else {
        let t = (p - a).dot(ab) / len_sq;
        a + ab * t.clamp(0.0, 1.0)
    }
}

fn closest_points_segments(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> (Vec2, Vec2) {
    let candidates = [
        (a0, closest_point_on_segment(a0, b0, b1)),
        (a1, closest_point_on_segment(a1, b0, b1)),
        (closest_point_on_segment(b0, a0, a1), b0),
        (closest_point_on_segment(b1, a0, a1), b1),
    ];
    let mut best = candidates[0];
    let mut best_d2 = best.0.distance_squared(best.1);
    for cand in candidates.iter().skip(1) {
        let d2 = cand.0.distance_squared(cand.1);
        if d2 < best_d2 {
            best = *cand;
            best_d2 = d2;
        }
    }
    best
}

struct ContactManifold {
    normal: Vec2,
    points: [Vec2; 2],
    pens: [f32; 2],
    count: usize,
}

/// 2D Separating Axis Theorem OBB-vs-OBB with Sutherland-Hodgman edge clipping for 1-2 contact points.
/// Returns `normal` pointing strictly from `A -> B`.
fn sat_obb_obb_manifold(a: &BlockBody, b: &BlockBody) -> Option<ContactManifold> {
    let (ax, ay) = a.axes();
    let (bx, by) = b.axes();
    let axes = [ax, ay, bx, by];

    let diff = b.pos - a.pos;
    let mut min_overlap = f32::MAX;
    let mut best_idx = 0usize;
    let mut best_normal = Vec2::Y;

    for (idx, &axis) in axes.iter().enumerate() {
        let proj_a = a.half.x * ax.dot(axis).abs() + a.half.y * ay.dot(axis).abs();
        let proj_b = b.half.x * bx.dot(axis).abs() + b.half.y * by.dot(axis).abs();
        let dist = diff.dot(axis).abs();
        let overlap = proj_a + proj_b - dist;
        if overlap <= 0.0 {
            return None;
        }
        // Slight preference for first axes on near-ties reduces axis-switching jitter
        let bias = if idx < 2 { 1.0 } else { 1.002 };
        if overlap * bias < min_overlap {
            min_overlap = overlap;
            best_idx = idx;
            best_normal = if diff.dot(axis) < 0.0 { -axis } else { axis };
        }
    }

    let ref_is_a = best_idx < 2;
    let (ref_body, inc_body, ref_normal) = if ref_is_a {
        (a, b, best_normal)
    } else {
        (b, a, -best_normal)
    };

    // Reference face center, side tangent, and extents
    let (rx, ry) = ref_body.axes();
    let (ref_extent_n, ref_side_axis, ref_extent_s) = if ref_normal.dot(rx).abs() > 0.5 {
        (ref_body.half.x, ry, ref_body.half.y)
    } else {
        (ref_body.half.y, rx, ref_body.half.x)
    };
    let ref_face_center = ref_body.pos + ref_normal * ref_extent_n;
    let ref_plane_c = ref_normal.dot(ref_face_center);

    // Find incident face on `inc_body` (face whose outward normal is most anti-parallel to `ref_normal`)
    let inc_seg = find_incident_face(inc_body, ref_normal);

    // Clip incident face segment against the two side planes of the reference face
    let side_c_pos = ref_side_axis.dot(ref_face_center) + ref_extent_s;
    let side_c_neg = -ref_side_axis.dot(ref_face_center) + ref_extent_s;

    let Some(clipped1) = clip_segment_to_plane(inc_seg, ref_side_axis, side_c_pos) else {
        return None;
    };
    let Some(clipped2) = clip_segment_to_plane(clipped1, -ref_side_axis, side_c_neg) else {
        return None;
    };

    let mut points = [Vec2::ZERO; 2];
    let mut pens = [0.0_f32; 2];
    let mut count = 0usize;

    for pt in clipped2 {
        let sep = ref_normal.dot(pt) - ref_plane_c;
        if sep <= 0.005 {
            points[count] = pt;
            pens[count] = (-sep).max(0.0);
            count += 1;
        }
    }

    if count == 0 {
        // Fallback single deepest point if numerical precision missed clip
        let mid = (clipped2[0] + clipped2[1]) * 0.5;
        points[0] = mid;
        pens[0] = min_overlap;
        count = 1;
    }

    Some(ContactManifold {
        normal: best_normal,
        points,
        pens,
        count,
    })
}

fn find_incident_face(body: &BlockBody, ref_normal: Vec2) -> [Vec2; 2] {
    let (bx, by) = body.axes();
    let face_normals = [bx, -bx, by, -by];
    let mut min_dot = f32::MAX;
    let mut best = 0usize;
    for (i, &n) in face_normals.iter().enumerate() {
        let d = n.dot(ref_normal);
        if d < min_dot {
            min_dot = d;
            best = i;
        }
    }
    let ex = bx * body.half.x;
    let ey = by * body.half.y;
    match best {
        0 => [body.pos + ex - ey, body.pos + ex + ey], // +x face
        1 => [body.pos - ex + ey, body.pos - ex - ey], // -x face
        2 => [body.pos + ex + ey, body.pos - ex + ey], // +y face
        _ => [body.pos - ex - ey, body.pos + ex - ey], // -y face
    }
}

/// Clip segment `[p0, p1]` to half-space `normal.dot(p) <= offset`.
fn clip_segment_to_plane(seg: [Vec2; 2], normal: Vec2, offset: f32) -> Option<[Vec2; 2]> {
    let d0 = normal.dot(seg[0]) - offset;
    let d1 = normal.dot(seg[1]) - offset;
    let mut out = [Vec2::ZERO; 2];
    let mut n = 0usize;

    if d0 <= 0.0 {
        out[n] = seg[0];
        n += 1;
    }
    if d1 <= 0.0 {
        out[n] = seg[1];
        n += 1;
    }
    if (d0 * d1) < 0.0 && n < 2 {
        let t = d0 / (d0 - d1);
        out[n] = seg[0] + (seg[1] - seg[0]) * t;
        n += 1;
    }

    if n == 2 {
        Some(out)
    } else if n == 1 {
        Some([out[0], out[0]])
    } else {
        None
    }
}

/// Whether the segment `a -> b` passes through `obb` shrunk by `shrink` on every side.
fn segment_hits_obb(a: Vec2, b: Vec2, obb: &BlockBody, shrink: f32) -> bool {
    let (ax, ay) = obb.axes();
    let hx = obb.half.x - shrink;
    let hy = obb.half.y - shrink;
    if hx <= 0.0 || hy <= 0.0 {
        return false;
    }
    let ra = a - obb.pos;
    let rb = b - obb.pos;
    let (p0, p1) = (
        Vec2::new(ra.dot(ax), ra.dot(ay)),
        Vec2::new(rb.dot(ax), rb.dot(ay)),
    );
    let d = p1 - p0;
    let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
    for (p, dir, h) in [(p0.x, d.x, hx), (p0.y, d.y, hy)] {
        if dir.abs() < 1e-7 {
            if p.abs() > h {
                return false;
            }
        } else {
            let (mut ta, mut tb) = ((-h - p) / dir, (h - p) / dir);
            if ta > tb {
                std::mem::swap(&mut ta, &mut tb);
            }
            t0 = t0.max(ta);
            t1 = t1.min(tb);
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Circle-vs-OBB collision returning `(normal circle->obb, penetration, contact_pt)`.
fn circle_vs_obb(center: Vec2, radius: f32, obb: &BlockBody) -> Option<(Vec2, f32, Vec2)> {
    let (ax, ay) = obb.axes();
    let rel = center - obb.pos;
    let local_x = rel.dot(ax);
    let local_y = rel.dot(ay);

    let clamped_x = local_x.clamp(-obb.half.x, obb.half.x);
    let clamped_y = local_y.clamp(-obb.half.y, obb.half.y);

    let closest = obb.pos + ax * clamped_x + ay * clamped_y;
    let diff = closest - center;
    let dist_sq = diff.length_squared();

    if dist_sq >= radius * radius {
        return None;
    }

    if dist_sq > 1e-8 {
        let dist = dist_sq.sqrt();
        Some((diff / dist, radius - dist, closest))
    } else {
        let dx = obb.half.x - local_x.abs();
        let dy = obb.half.y - local_y.abs();
        let (normal, pen) = if dx < dy {
            let n = if local_x >= 0.0 { -ax } else { ax };
            (n, dx + radius)
        } else {
            let n = if local_y >= 0.0 { -ay } else { ay };
            (n, dy + radius)
        };
        Some((normal, pen, closest))
    }
}

#[cfg(test)]
#[path = "sim_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "balance_tests.rs"]
mod balance_tests;

#[cfg(test)]
#[path = "fuzz_tests.rs"]
mod fuzz_tests;
