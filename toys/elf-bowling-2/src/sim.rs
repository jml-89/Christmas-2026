use engine::sim::Rng;
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::balls::BallKind;
use crate::perks::PerkLoadout;
use crate::rules::RollStyleStats;
use crate::stages::{
    HazardKind, LaneHazard, LaneLayout, LaneRamp, MogulBump, OilProfile, RailSegment, StageId, SurfaceZone,
    SurfaceZoneKind, TrackGap, WindZone,
};

pub const LANE_HALF_WIDTH: f32 = 1.04;
pub const GUTTER_CENTER_X: f32 = 1.24;
pub const LANE_START_Z: f32 = 1.4;
pub const BALL_START_Z: f32 = 0.75;
pub const PIT_HALF_WIDTH: f32 = 1.48;

pub const BALL_RADIUS: f32 = 0.168;
pub const BALL_MASS: f32 = 6.8;

pub const ELF_BASE_RADIUS: f32 = 0.132;
pub const ELF_BASE_HEIGHT: f32 = 0.68;
pub const ELF_BASE_COM_Y: f32 = 0.255;
pub const ELF_BASE_MASS: f32 = 1.62;

const GRAVITY: f32 = 9.81 * 1.18;
/// Fastest an elf can be thrown, however many blasts stack up on it.
const MAX_ELF_SPEED: f32 = 42.0;
/// Racks bigger than this are a crowd: a wave has two hundred elves to spend itself on. Smaller
/// racks have to make every elf count, so theirs stand firmer and their crackers pop softer.
const CROWD_RACK: usize = 16;
/// How much harder a rank-and-file elf in a small rack rights itself than one in a crowd.
const SMALL_RACK_FOOTING: f32 = 1.6;
/// Cracker blast strength in a small rack, where one full-strength pop reaches most of the deck.
const SMALL_RACK_CRACKER: f32 = 0.75;
/// Longest a roll is held open past its time limit for a ball that is still rolling with the rack
/// untouched (a gate can knock a soft throw back up a downhill lane, twice over).
const LATE_BALL_GRACE: f32 = 4.0;
/// The least time a rack gets to fall over after the first thing touches it.
const LATE_BALL_SETTLE: f32 = 3.0;
/// A ball bounced into the air can sail clean over the gutter: this far past the lane's edge it is
/// out of the roll (the aim line stops there, and the roll stops waiting for it).
const OFF_LANE_MARGIN: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Aiming,
    Rolling,
    Result,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElfKind {
    Regular = 0,
    Dodger = 1,
    Heavy = 2,
    Cracker = 3,
    Kingpin = 4,
    /// The final boss: a Kingpin four times the height, in five layers of armor.
    Colossus = 5,
}

impl ElfKind {
    pub fn radius(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_RADIUS,
            ElfKind::Dodger => 0.126,
            ElfKind::Heavy => 0.168,
            ElfKind::Cracker => 0.136,
            ElfKind::Kingpin => 0.225,
            ElfKind::Colossus => 0.50,
        }
    }

    pub fn height(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_HEIGHT,
            ElfKind::Dodger => 0.66,
            ElfKind::Heavy => 0.78,
            ElfKind::Cracker => 0.70,
            ElfKind::Kingpin => 1.16,
            ElfKind::Colossus => 2.60,
        }
    }

    pub fn com_y(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_COM_Y,
            ElfKind::Dodger => 0.245,
            ElfKind::Heavy => 0.295,
            ElfKind::Cracker => 0.265,
            ElfKind::Kingpin => 0.43,
            ElfKind::Colossus => 0.98,
        }
    }

    pub fn mass(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_MASS,
            ElfKind::Dodger => 1.50,
            ElfKind::Heavy => 4.60,
            ElfKind::Cracker => 1.55,
            ElfKind::Kingpin => 6.40,
            ElfKind::Colossus => 30.0,
        }
    }

    pub fn points(self) -> u32 {
        match self {
            ElfKind::Regular => 10,
            ElfKind::Dodger => 15,
            ElfKind::Heavy => 25,
            ElfKind::Cracker => 20,
            ElfKind::Kingpin => 120,
            ElfKind::Colossus => 500,
        }
    }

    pub fn visual_scale(self) -> f32 {
        match self {
            ElfKind::Regular => 1.0,
            ElfKind::Dodger => 0.96,
            ElfKind::Heavy => 1.18,
            ElfKind::Cracker => 1.03,
            ElfKind::Kingpin => 1.66,
            ElfKind::Colossus => 3.80,
        }
    }

    /// Layers of armor a boss starts with; each solid hit or blast strips one.
    pub fn starting_armor(self) -> u8 {
        match self {
            ElfKind::Kingpin => 2,
            ElfKind::Colossus => 5,
            _ => 0,
        }
    }

    pub fn is_boss(self) -> bool {
        self.starting_armor() > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    BallLanded {
        intensity: f32,
    },
    BallElfHit {
        intensity: f32,
        elf_id: usize,
        elf_kind: ElfKind,
    },
    ElfElfHit {
        intensity: f32,
    },
    RailBank {
        intensity: f32,
        pos: Vec3,
    },
    EdgeSave {
        pos: Vec3,
    },
    BumperHit {
        intensity: f32,
        pos: Vec3,
    },
    BoostPad {
        pos: Vec3,
    },
    SpringPadBounce {
        pos: Vec3,
    },
    RampLaunch {
        pos: Vec3,
    },
    PowerTriggered {
        kind: BallKind,
        pos: Vec3,
        mid_air: bool,
    },
    CrackerExploded {
        pos: Vec3,
        radius: f32,
    },
    BombExploded {
        pos: Vec3,
        radius: f32,
    },
    ShockwaveSlam {
        pos: Vec3,
        radius: f32,
    },
    KingpinArmorCrack {
        pos: Vec3,
    },
    KingpinCrownPop {
        pos: Vec3,
        giant: bool,
    },
    KingpinDown {
        pos: Vec3,
        giant: bool,
    },
    GravityWellOpened {
        pos: Vec3,
        radius: f32,
    },
    GravityWellCollapsed {
        pos: Vec3,
        radius: f32,
    },
    PopcornPop {
        pos: Vec3,
        radius: f32,
    },
    PartingGift {
        pos: Vec3,
        radius: f32,
    },
    /// Overkill finale: the deck gives way and everything on it drops into the valley.
    LaneBroken,
    GutterEntered,
    FallOut {
        pos: Vec3,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowCommand {
    pub start_x: f32,
    pub power: f32,
    pub aim_angle: f32,
    pub spin: f32,
}

/// How the aim-guide line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimPreviewEnd {
    /// The ball reaches a standing (or already toppled) elf: the last point is the contact spot.
    ElfImpact,
    /// The ball drops into a gutter.
    Gutter,
    /// The ball falls off a sky-edge or into a chasm.
    FellOut,
    /// The ball stalls, is knocked back up the lane or clean out of it, or rolls off the deck
    /// without touching an elf.
    Missed,
    /// The roll was still going when the preview ran out of time.
    Undecided,
}

impl AimPreviewEnd {
    /// Whether this throw is lost before it reaches any elf.
    pub fn is_miss(self) -> bool {
        matches!(self, Self::Gutter | Self::FellOut | Self::Missed)
    }
}

/// The aim-guide line for one throw, see [`Bowling2Sim::preview_trajectory`].
#[derive(Clone, Debug)]
pub struct AimPreview {
    /// Evenly spaced points under the ball, from the launch spot to where the line ends.
    pub points: Vec<Vec3>,
    /// Where the ball bounces off a bumper, gate, rail or edge-save along the way.
    pub bounces: Vec<Vec3>,
    pub end: AimPreviewEnd,
    /// Seconds of roll the line covers.
    pub duration: f32,
}

#[derive(Clone, Debug)]
pub struct Ball {
    pub id: usize,
    pub kind: BallKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    pub ang_vel: Vec3,
    pub radius: f32,
    pub base_radius: f32,
    pub mass: f32,
    pub base_mass: f32,
    pub growth_dist: f32,
    pub in_gutter: bool,
    pub fell_out: bool,
    pub gutter_side: f32,
    pub edge_saves_left: u8,
    pub launched: bool,
    pub grounded: bool,
    pub on_ramp_idx: Option<usize>,
    pub banked_off_rail: bool,
    pub exploded: bool,
    pub is_helper: bool,
    pub hit_elf_count: u32,
    /// Parting Gift already went off for this ball.
    pub parting_done: bool,
}

/// No perk stack, however silly, grows a ball past this.
pub const MAX_BALL_RADIUS: f32 = 1.5;

/// A black hole ball's open singularity.
#[derive(Clone, Copy, Debug)]
pub struct GravityWell {
    pub pos: Vec3,
    pub age: f32,
    pub duration: f32,
    pub radius: f32,
}

impl Ball {
    pub fn at_start(start_x: f32, kind: BallKind, perks: &PerkLoadout, stage: StageId) -> Self {
        let (stage_radius, stage_mass) = stage.ball_growth();
        let radius =
            (BALL_RADIUS * kind.base_radius_scale() * perks.ball_radius_scale() * stage_radius).min(MAX_BALL_RADIUS);
        let mass = BALL_MASS * kind.base_mass_scale() * perks.ball_mass_scale() * stage_mass;
        Self {
            id: 0,
            kind,
            pos: Vec3::new(start_x.clamp(-0.66, 0.66), radius, BALL_START_Z),
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            radius,
            base_radius: radius,
            mass,
            base_mass: mass,
            growth_dist: 0.0,
            in_gutter: false,
            fell_out: false,
            gutter_side: 0.0,
            edge_saves_left: kind.built_in_edge_saves() + perks.bonus_edge_saves(),
            launched: false,
            grounded: true,
            on_ramp_idx: None,
            banked_off_rail: false,
            exploded: false,
            is_helper: false,
            hit_elf_count: 0,
            parting_done: false,
        }
    }

    /// Scale the ball in place (resting on the same spot); mass follows the cross-section.
    fn grow_by(&mut self, factor: f32) {
        let new_r = (self.radius * factor).min(MAX_BALL_RADIUS).max(self.radius);
        let ratio = new_r / self.radius;
        self.pos.y += new_r - self.radius;
        self.radius = new_r;
        self.mass *= ratio * ratio;
    }

    pub fn inv_mass(&self) -> f32 {
        1.0 / self.mass.max(0.2)
    }

    pub fn inv_inertia(&self) -> f32 {
        let inertia = 0.4 * self.mass * self.radius * self.radius;
        1.0 / inertia.max(1e-4)
    }

    fn from_throw(cmd: ThrowCommand, kind: BallKind, perks: &PerkLoadout, stage: StageId) -> Self {
        let mut ball = Self::at_start(cmd.start_x, kind, perks, stage);
        let power = cmd.power.clamp(0.0, 1.0);
        // Wider speed spread (5.4..15.0) so Power timing genuinely matters for chasm jumps, hills & snowdrifts!
        let speed = (5.4 + power * 9.6) * kind.speed_mult() * perks.speed_scale();
        let angle = cmd.aim_angle.clamp(-0.36, 0.36);
        let fwd = Vec3::new(angle.sin(), 0.0, -angle.cos());
        let right = Vec3::new(angle.cos(), 0.0, angle.sin());

        ball.pos.y = ball.radius + 0.060 + power * 0.04;
        ball.vel = fwd * speed + Vec3::new(0.0, 0.36 + power * 0.20, 0.0);
        ball.grounded = false;

        let forward_roll_omega = -right * (speed / ball.radius) * 0.52;
        let side_rev_rate = cmd.spin.clamp(-1.0, 1.0) * (58.0 + power * 24.0) * perks.spin_scale();
        let side_roll_omega = fwd * side_rev_rate;
        let axis_tilt_omega = Vec3::new(0.0, -cmd.spin.clamp(-1.0, 1.0) * 5.0, 0.0);

        ball.ang_vel = forward_roll_omega + side_roll_omega + axis_tilt_omega;
        ball.launched = true;
        ball
    }
}

#[derive(Clone, Debug)]
pub struct ElfPin {
    pub id: usize,
    pub kind: ElfKind,
    pub is_golden: bool,
    pub home_pos: Vec3,
    pub com: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    pub ang_vel: Vec3,
    pub knocked: bool,
    pub hit: bool,
    pub removed: bool,
    pub idle_phase: f32,
    pub variant: u8,
    pub dodge_amp: f32,
    pub dodge_speed: f32,
    pub armor: u8,
    pub cracker_fuse: Option<f32>,
    pub cracker_detonated: bool,
    pub crushed_by_avalanche: bool,
    pub banked_hit: bool,
    /// Snowball Effect: this elf has already grown a ball this roll.
    pub fed_snowball: bool,
}

impl ElfPin {
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: usize,
        x: f32,
        floor_y: f32,
        z: f32,
        kind: ElfKind,
        is_golden: bool,
        idle_phase: f32,
        variant: u8,
        dodge_amp: f32,
        dodge_speed: f32,
    ) -> Self {
        let home = Vec3::new(x, floor_y, z);
        let com_y = kind.com_y();
        Self {
            id,
            kind,
            is_golden,
            home_pos: home,
            com: Vec3::new(x, floor_y + com_y, z),
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            knocked: false,
            hit: false,
            removed: false,
            idle_phase,
            variant,
            dodge_amp,
            dodge_speed,
            armor: kind.starting_armor(),
            cracker_fuse: None,
            cracker_detonated: false,
            crushed_by_avalanche: false,
            banked_hit: false,
            fed_snowball: false,
        }
    }

    pub fn radius(&self) -> f32 {
        self.kind.radius()
    }

    pub fn com_y(&self) -> f32 {
        self.kind.com_y()
    }

    /// The Colossus is hollow chocolate under the armor: once it is gone he weighs a third as much.
    pub fn mass(&self) -> f32 {
        if self.kind == ElfKind::Colossus && self.armor == 0 {
            9.5
        } else {
            self.kind.mass()
        }
    }

    pub fn inv_mass(&self) -> f32 {
        1.0 / self.mass()
    }

    /// No part of the elf is further than this from its centre of mass.
    fn reach(&self) -> f32 {
        self.kind.height() - self.com_y()
    }

    pub fn boots_pos(&self) -> Vec3 {
        self.com - self.rot * Vec3::new(0.0, self.com_y(), 0.0)
    }

    pub fn render_transform(&self) -> Mat4 {
        Mat4::from_translation(self.com)
            * Mat4::from_quat(self.rot)
            * Mat4::from_translation(Vec3::new(0.0, -self.com_y(), 0.0))
    }

    fn world_inv_inertia(&self) -> Mat3 {
        let s = self.kind.visual_scale();
        let m_ratio = self.mass() / ELF_BASE_MASS;
        let i_xz = 0.056 * m_ratio * s * s;
        let i_y = 0.018 * m_ratio * s * s;
        let r = Mat3::from_quat(self.rot);
        let inv_local = Mat3::from_diagonal(Vec3::new(1.0 / i_xz, 1.0 / i_y, 1.0 / i_xz));
        r * inv_local * r.transpose()
    }

    fn capsule_segment(&self) -> (Vec3, Vec3) {
        let up = self.rot * Vec3::Y;
        let com_y = self.com_y();
        let seg_a_y = self.radius();
        let seg_b_y = self.kind.height() - self.radius();
        let a = self.com + up * (seg_a_y - com_y);
        let b = self.com + up * (seg_b_y - com_y);
        (a, b)
    }

    fn velocity_at(&self, world_point: Vec3) -> Vec3 {
        self.vel + self.ang_vel.cross(world_point - self.com)
    }

    fn apply_impulse(&mut self, j: Vec3, world_point: Vec3) {
        let r = world_point - self.com;
        self.vel += j * self.inv_mass();
        self.ang_vel += self.world_inv_inertia() * r.cross(j);
    }
}

#[derive(Clone, Debug)]
pub struct Bowling2Sim {
    pub phase: Phase,
    pub stage: StageId,
    pub selected_ball: BallKind,
    pub perks: PerkLoadout,
    pub balls: Vec<Ball>,
    pub elves: Vec<ElfPin>,
    pub start_x: f32,
    pub elapsed: f32,
    pub hazard_speed_mult: f32,
    pub throw_elapsed: f32,
    pub settle_timer: f32,
    pub impacts: u32,
    /// `throw_elapsed` when the rack was first touched this roll.
    first_impact_at: Option<f32>,
    /// At least one 5th-tap power has gone off this roll.
    pub power_used: bool,
    /// 5th-tap charges still in hand this roll (more than one with Second Wind).
    pub powers_left: u8,
    /// Open Black Hole singularities.
    pub wells: Vec<GravityWell>,
    /// Overkill finale: the deck has given way.
    pub lane_broken: bool,
    /// Seconds since the lane broke.
    pub break_clock: f32,
    pub oil: OilProfile,
    pub layout: LaneLayout,
    pub hazards: Vec<LaneHazard>,
    pub ramps: Vec<LaneRamp>,
    pub moguls: Vec<MogulBump>,
    pub gaps: Vec<TrackGap>,
    pub surface_zones: Vec<SurfaceZone>,
    pub wind_zones: Vec<WindZone>,
    pub rail_segments: Vec<RailSegment>,
    boost_used: Vec<Vec<bool>>,
    standing_at_roll_start: usize,
    knocked_before_roll: Vec<bool>,
    cracker_chains_this_roll: u32,
    bank_hits_this_roll: u32,
    mid_air_power_this_roll: bool,
    fell_out_this_roll: bool,
    aftershock_cooldown: f32,
    popcorn_counter: u32,
    next_ball_id: usize,
    events: Vec<SimEvent>,
    rng: Rng,
}

impl Bowling2Sim {
    pub fn new(seed: u64) -> Self {
        let mut sim = Self {
            phase: Phase::Aiming,
            stage: StageId::WorkshopKickoff,
            selected_ball: BallKind::TripleSplit,
            perks: PerkLoadout::new(),
            balls: Vec::new(),
            elves: Vec::with_capacity(18),
            start_x: 0.0,
            elapsed: 0.0,
            hazard_speed_mult: 1.0,
            throw_elapsed: 0.0,
            settle_timer: 0.0,
            impacts: 0,
            first_impact_at: None,
            power_used: false,
            powers_left: 1,
            wells: Vec::new(),
            lane_broken: false,
            break_clock: 0.0,
            oil: StageId::WorkshopKickoff.oil_profile(),
            layout: StageId::WorkshopKickoff.layout(),
            hazards: Vec::new(),
            ramps: Vec::new(),
            moguls: Vec::new(),
            gaps: Vec::new(),
            surface_zones: Vec::new(),
            wind_zones: Vec::new(),
            rail_segments: Vec::new(),
            boost_used: Vec::new(),
            standing_at_roll_start: 10,
            knocked_before_roll: Vec::new(),
            cracker_chains_this_roll: 0,
            bank_hits_this_roll: 0,
            mid_air_power_this_roll: false,
            fell_out_this_roll: false,
            aftershock_cooldown: 0.0,
            popcorn_counter: 0,
            next_ball_id: 1,
            events: Vec::new(),
            rng: Rng::new(seed),
        };
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        sim
    }

    pub fn load_stage(&mut self, stage: StageId, perks: PerkLoadout) {
        self.load_stage_with_intensity(stage, perks, 1.0);
    }

    pub fn load_stage_with_intensity(&mut self, stage: StageId, perks: PerkLoadout, hazard_speed_mult: f32) {
        self.stage = stage;
        self.perks = perks;
        self.hazard_speed_mult = hazard_speed_mult.clamp(0.75, 1.75);
        self.oil = stage.oil_profile();
        self.layout = stage.layout();
        self.hazards = stage.hazards();
        self.ramps = stage.ramps();
        self.moguls = stage.moguls();
        self.gaps = stage.gaps();
        self.surface_zones = stage.surface_zones();
        self.wind_zones = stage.wind_zones();
        self.rail_segments = stage.rail_segments();
        self.reset_rack();
    }

    pub fn hazard_clock(&self) -> f32 {
        self.elapsed * self.hazard_speed_mult
    }

    pub fn set_selected_ball(&mut self, kind: BallKind) {
        self.selected_ball = kind;
        if self.phase == Phase::Aiming {
            self.balls = vec![self.fresh_ball()];
        }
    }

    pub fn primary_ball(&self) -> Option<&Ball> {
        self.balls.first()
    }

    fn fresh_ball(&self) -> Ball {
        Ball::at_start(self.start_x, self.selected_ball, &self.perks, self.stage)
    }

    /// Everything that starts over with each throw.
    fn reset_roll_state(&mut self) {
        self.next_ball_id = 1;
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.first_impact_at = None;
        self.power_used = false;
        self.powers_left = self.perks.power_charges();
        self.wells.clear();
        self.cracker_chains_this_roll = 0;
        self.bank_hits_this_roll = 0;
        self.mid_air_power_this_roll = false;
        self.fell_out_this_roll = false;
        self.aftershock_cooldown = 0.0;
        self.popcorn_counter = 0;
        self.events.clear();
        self.boost_used = vec![vec![false; self.hazards.len()]];
    }

    pub fn can_trigger_power(&self) -> bool {
        if self.phase != Phase::Rolling || self.powers_left == 0 {
            return false;
        }
        self.balls
            .first()
            .is_some_and(|b| b.launched && !b.in_gutter && !b.fell_out && b.pos.z > self.layout.deck_end_z - 1.2)
    }

    pub fn surface_y_for_shadow(&self, x: f32, z: f32) -> f32 {
        if z < self.layout.deck_end_z || self.lane_broken {
            return self.layout.yonder_floor_y();
        }
        let local_x = x - self.layout.center_x(z);
        let hw = self.layout.half_width_at(z);
        if self.gaps.iter().any(|g| g.contains(local_x, z)) {
            return self.layout.yonder_floor_y();
        }
        if self.layout.sky_edges && local_x.abs() > hw + 0.05 {
            return self.layout.yonder_floor_y();
        }
        if !self.layout.sky_edges && local_x.abs() > PIT_HALF_WIDTH {
            return self.layout.yonder_floor_y();
        }
        self.layout.sample_surface_at(x, z, &self.moguls, self.hazard_clock()).0
    }

    pub fn reset_rack(&mut self) {
        self.phase = Phase::Aiming;
        self.start_x = 0.0;
        self.balls = vec![self.fresh_ball()];
        self.lane_broken = false;
        self.break_clock = 0.0;
        self.reset_roll_state();

        self.elves.clear();
        let mut specs = self.stage.formation();

        // Apply Cracker Party perk: promote up to `extra_crackers` Regular elves into Cracker elves.
        let mut extra_crackers = self.perks.extra_crackers();
        if extra_crackers > 0 {
            for spec in &mut specs {
                if extra_crackers == 0 {
                    break;
                }
                if spec.kind == ElfKind::Regular {
                    spec.kind = ElfKind::Cracker;
                    extra_crackers -= 1;
                }
            }
        }

        // Apply Golden Fever perk: paint up to `golden_elf_count` non-Kingpin elves Golden VIP!
        let golden_target = self.perks.golden_elf_count().min(3);
        let mut golden_indices = Vec::new();
        if golden_target > 0 {
            for (i, s) in specs.iter().enumerate() {
                if !s.kind.is_boss() && golden_indices.len() < golden_target && (i % 3 == 1 || specs.len() <= 5) {
                    golden_indices.push(i);
                }
            }
            if golden_indices.is_empty() && !specs.is_empty() {
                golden_indices.push(0);
            }
        }

        let head_z = self.layout.head_pin_z;
        let deck_x = self.layout.pin_deck_x();
        let deck_y = self.layout.deck_y();

        for (id, spec) in specs.into_iter().enumerate() {
            let x = deck_x + spec.dx;
            let z = head_z + spec.dz;
            let phase = self.rng.range_f32(0.0, std::f32::consts::TAU);
            let variant = (id % 3) as u8;
            let is_golden = golden_indices.contains(&id);
            self.elves.push(ElfPin::new(
                id,
                x,
                deck_y,
                z,
                spec.kind,
                is_golden,
                phase,
                variant,
                spec.dodge_amp,
                spec.dodge_speed,
            ));
        }

        self.standing_at_roll_start = self.elves.len();
        self.knocked_before_roll = vec![false; self.elves.len()];
    }

    pub fn prepare_next_roll(&mut self, full_rack: bool) {
        if full_rack {
            self.reset_rack();
            return;
        }
        self.phase = Phase::Aiming;
        self.start_x = 0.0;
        self.balls = vec![self.fresh_ball()];
        self.reset_roll_state();

        let deck_y = self.layout.deck_y();
        for elf in &mut self.elves {
            if elf.knocked || elf.removed {
                elf.removed = true;
                elf.knocked = true;
                elf.vel = Vec3::ZERO;
                elf.ang_vel = Vec3::ZERO;
            } else {
                elf.com.y = deck_y + elf.com_y();
                elf.vel = Vec3::ZERO;
                elf.rot = Quat::IDENTITY;
                elf.ang_vel = Vec3::ZERO;
                elf.hit = false;
                elf.cracker_fuse = None;
                elf.crushed_by_avalanche = false;
                elf.banked_hit = false;
                elf.fed_snowball = false;
            }
        }
        self.standing_at_roll_start = self.standing_count();
        self.knocked_before_roll = self.elves.iter().map(|e| e.knocked || e.removed).collect();
    }

    pub fn drain_events(&mut self) -> Vec<SimEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn set_start_x(&mut self, x: f32) {
        if self.phase != Phase::Aiming {
            return;
        }
        self.start_x = x.clamp(-0.66, 0.66);
        if let Some(ball) = self.balls.first_mut() {
            ball.pos.x = self.start_x;
        }
    }

    pub fn launch(&mut self, cmd: ThrowCommand) {
        if self.phase != Phase::Aiming {
            return;
        }
        self.standing_at_roll_start = self.standing_count();
        self.knocked_before_roll = self.elves.iter().map(|e| e.knocked || e.removed).collect();
        self.start_x = cmd.start_x.clamp(-0.66, 0.66);
        self.balls = vec![Ball::from_throw(cmd, self.selected_ball, &self.perks, self.stage)];
        self.phase = Phase::Rolling;
        self.reset_roll_state();
    }

    /// 5th-tap Mid-Roll Super Power! Returns `true` if successfully fired.
    pub fn trigger_power(&mut self) -> bool {
        if !self.can_trigger_power() {
            return false;
        }
        self.power_used = true;
        self.powers_left -= 1;
        let primary = self.balls[0].clone();
        let surf_y = self.surface_y_for_shadow(primary.pos.x, primary.pos.z);
        let mid_air = !primary.grounded && primary.pos.y > surf_y + primary.radius + 0.14;
        if mid_air {
            self.mid_air_power_this_roll = true;
        }
        let blast_scale = self.perks.blast_scale();

        self.events.push(SimEvent::PowerTriggered {
            kind: primary.kind,
            pos: primary.pos,
            mid_air,
        });

        match primary.kind {
            BallKind::TripleSplit => {
                // Split into 3 (or 5 / 7 with MegaSplit) live rigid-body bowling balls!
                // Side balls are nimbler and have no edge-save shields, so splitting too early on narrow bridges is risky!
                let total_balls = 3 + self.perks.extra_split_balls();
                let side_pairs = (total_balls - 1) / 2;
                let base_horiz = Vec3::new(primary.vel.x, 0.0, primary.vel.z);
                let speed = base_horiz.length().max(6.8);
                let base_angle = base_horiz.x.atan2(-base_horiz.z);

                self.balls[0].vel.x = base_angle.sin() * speed;
                self.balls[0].vel.z = -base_angle.cos() * speed;

                for pair in 1..=side_pairs {
                    let spread = 0.22 * (pair as f32);
                    for sign in [-1.0_f32, 1.0_f32] {
                        let a = base_angle + sign * spread;
                        let mut clone = primary.clone();
                        clone.id = self.next_ball_id;
                        self.next_ball_id += 1;
                        clone.is_helper = true;
                        clone.edge_saves_left = 0;
                        clone.radius = primary.radius * 0.78;
                        clone.base_radius = clone.radius;
                        clone.mass = primary.mass * 0.60;
                        clone.base_mass = clone.mass;
                        clone.pos.x += sign * (clone.radius * 1.45 * pair as f32);
                        clone.vel = Vec3::new(a.sin() * speed * 0.95, primary.vel.y.max(0.42), -a.cos() * speed * 0.95);
                        clone.hit_elf_count = 0;
                        self.balls.push(clone);
                        self.boost_used.push(vec![false; self.hazards.len()]);
                    }
                }
            }
            BallKind::Avalanche => {
                // Focused Mega Slam! Surge forward + tight seismic shockwave that shatters Heavy Bakers!
                let slam_radius = 1.60 * blast_scale;
                self.balls[0].vel.y = self.balls[0].vel.y.max(0.0) + 1.1;
                self.balls[0].vel.z -= 1.6;
                // Never a shrink: Snowball Effect may already have it past the slam's own ceiling.
                let ball = &mut self.balls[0];
                let slam_radius_cap = (ball.base_radius * 1.55).max(ball.radius);
                let grown = (ball.radius * 1.10).min(slam_radius_cap);
                ball.pos.y += grown - ball.radius;
                ball.radius = grown;
                ball.mass *= 1.18;
                let center = self.balls[0].pos;
                self.apply_radial_blast(center, slam_radius, 10.2 * blast_scale, true);
                self.events.push(SimEvent::ShockwaveSlam {
                    pos: center,
                    radius: slam_radius,
                });
                self.maybe_spawn_mega_split_helpers(&primary);
            }
            BallKind::CrackerBomb => {
                // Skill-timed festive detonation right where the ball is!
                let blast_radius = 1.80 * blast_scale;
                self.balls[0].exploded = true;
                let center = self.balls[0].pos;
                self.apply_radial_blast(center, blast_radius, 11.6 * blast_scale, false);
                self.events.push(SimEvent::BombExploded {
                    pos: center,
                    radius: blast_radius,
                });
                self.maybe_spawn_mega_split_helpers(&primary);
            }
            BallKind::StarPinball => {
                // Magnet Curve! Steers velocity up to ~39 degrees toward the nearest standing elf ahead!
                let cur_horiz = Vec3::new(primary.vel.x, 0.0, primary.vel.z);
                let cur_speed = cur_horiz.length().max(7.8);
                let cur_angle = cur_horiz.x.atan2(-cur_horiz.z);

                let target_pos = self.find_magnet_target(primary.pos);
                let to_target = Vec3::new(target_pos.x - primary.pos.x, 0.0, target_pos.z - primary.pos.z);
                let target_angle = if to_target.length_squared() > 0.04 {
                    to_target.x.atan2(-to_target.z)
                } else {
                    cur_angle
                };

                let mut delta = target_angle - cur_angle;
                while delta > std::f32::consts::PI {
                    delta -= std::f32::consts::TAU;
                }
                while delta < -std::f32::consts::PI {
                    delta += std::f32::consts::TAU;
                }
                let max_turn = 0.68_f32; // ~39 deg max correction (skill-based, not 360 aimbot!)
                let new_angle = cur_angle + delta.clamp(-max_turn, max_turn);
                let new_speed = (cur_speed * 1.12).min(15.2);

                self.balls[0].vel.x = new_angle.sin() * new_speed;
                self.balls[0].vel.z = -new_angle.cos() * new_speed;
                self.balls[0].vel.y = self.balls[0].vel.y.max(0.28);
                self.maybe_spawn_mega_split_helpers(&primary);
            }
            BallKind::BlackHole => {
                // The ball drops anchor and tears a hole just above the deck: everything in reach is
                // dragged into one heap, then the collapse throws the heap back out.
                let radius = 1.6 * blast_scale;
                let center = primary.pos + Vec3::new(0.0, 0.42, 0.0);
                self.balls[0].vel.x *= 0.30;
                self.balls[0].vel.z *= 0.30;
                self.apply_radial_blast(center, radius * 0.5, 3.4, false);
                self.wells.push(GravityWell {
                    pos: center,
                    age: 0.0,
                    duration: 0.95,
                    radius,
                });
                self.events.push(SimEvent::GravityWellOpened { pos: center, radius });
                self.maybe_spawn_mega_split_helpers(&primary);
            }
            BallKind::JumboJingle => {
                // EMBIGGEN: well over twice the size, three times the weight, and a hop to land with.
                let ball = &mut self.balls[0];
                let before = ball.radius;
                ball.grow_by(2.3);
                ball.mass *= 0.62_f32.max(before / ball.radius);
                ball.vel.y = ball.vel.y.max(0.0) + 1.5;
                ball.grounded = false;
                let center = ball.pos;
                let radius = ball.radius + 0.55 * blast_scale;
                self.apply_radial_blast(center, radius, 5.0 * blast_scale, false);
                self.events.push(SimEvent::ShockwaveSlam { pos: center, radius });
                self.maybe_spawn_mega_split_helpers(&primary);
            }
        }
        true
    }

    /// Overkill finale: the deck gives way. Every elf and ball still on it is thrown into the valley.
    pub fn break_lane(&mut self) {
        if self.lane_broken {
            return;
        }
        self.lane_broken = true;
        self.break_clock = 0.0;
        self.wells.clear();
        let centre = Vec3::new(
            self.layout.pin_deck_x(),
            self.layout.deck_y(),
            self.layout.head_pin_z - self.layout.deck_depth() * 0.5,
        );
        for elf in &mut self.elves {
            if elf.removed {
                continue;
            }
            let out = Vec3::new(elf.com.x - centre.x, 0.0, elf.com.z - centre.z);
            let kick = self.rng.range_f32(1.2, 3.4);
            elf.vel += out.normalize_or_zero() * kick + Vec3::Y * self.rng.range_f32(2.0, 5.5);
            elf.ang_vel += Vec3::new(
                self.rng.range_f32(-7.0, 7.0),
                self.rng.range_f32(-4.0, 4.0),
                self.rng.range_f32(-7.0, 7.0),
            );
            elf.hit = true;
            elf.knocked = true;
        }
        for ball in &mut self.balls {
            ball.fell_out = true;
            ball.grounded = false;
            ball.vel.y += 3.0;
        }
        self.events.push(SimEvent::LaneBroken);
    }

    fn maybe_spawn_mega_split_helpers(&mut self, primary: &Ball) {
        let extra = self.perks.extra_split_balls();
        if extra == 0 {
            return;
        }
        let speed = Vec3::new(primary.vel.x, 0.0, primary.vel.z).length().max(7.2);
        let base_angle = primary.vel.x.atan2(-primary.vel.z);
        let count = (extra / 2).min(2);
        for i in 0..count {
            let sign = if i % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
            let a = base_angle + sign * 0.22;
            let mut helper = primary.clone();
            helper.id = self.next_ball_id;
            self.next_ball_id += 1;
            helper.is_helper = true;
            helper.edge_saves_left = 0;
            helper.exploded = true;
            helper.radius = BALL_RADIUS * 0.72;
            helper.base_radius = helper.radius;
            helper.mass = BALL_MASS * 0.52;
            helper.base_mass = helper.mass;
            helper.pos.x += sign * 0.26;
            helper.vel = Vec3::new(a.sin() * speed * 0.94, 0.55, -a.cos() * speed * 0.94);
            helper.hit_elf_count = 0;
            self.balls.push(helper);
            self.boost_used.push(vec![false; self.hazards.len()]);
        }
    }

    fn find_magnet_target(&self, ball_pos: Vec3) -> Vec3 {
        let mut best: Option<(f32, Vec3)> = None;
        for elf in &self.elves {
            if elf.removed || elf.knocked {
                continue;
            }
            let dz = ball_pos.z - elf.com.z;
            let dist = (elf.com - ball_pos).length();
            let score = if dz > -0.3 && dist < 8.5 { dist } else { dist + 14.0 };
            if best.is_none_or(|(b, _)| score < b) {
                best = Some((score, elf.com));
            }
        }
        best.map(|(_, p)| p).unwrap_or(Vec3::new(
            self.layout.pin_deck_x(),
            self.layout.deck_y(),
            self.layout.head_pin_z,
        ))
    }

    fn apply_radial_blast(&mut self, center: Vec3, radius: f32, strength: f32, is_avalanche: bool) {
        let mut armor_crack_pos = None;
        let mut crown_pop_pos = None;

        // Crowd shielding: the nearest elves soak up a blast. The first `BLAST_FRONT_ROW` in reach
        // take all of it and every `BLAST_SHIELD_HALVING` behind them halve what is left, so a blast
        // clears a hole in a 200-elf rack, not the deck.
        const BLAST_FRONT_ROW: usize = 6;
        const BLAST_SHIELD_HALVING: f32 = 2.0;
        let mut in_reach: Vec<(f32, usize)> = self
            .elves
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.removed)
            .map(|(i, e)| ((e.com - center).length(), i))
            .filter(|&(dist, _)| dist <= radius)
            .collect();
        in_reach.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Only elves still on their feet shield the ones behind them.
        let mut rank = 0usize;
        for (dist, idx) in in_reach {
            let shield = if rank < BLAST_FRONT_ROW {
                1.0
            } else {
                0.5_f32.powf((rank + 1 - BLAST_FRONT_ROW) as f32 / BLAST_SHIELD_HALVING)
            };
            let elf = &mut self.elves[idx];
            if !elf.knocked {
                rank += 1;
            }
            let diff = elf.com - center;
            let falloff = (1.0 - dist / radius).clamp(0.16, 1.0) * shield;
            let horiz_dir = Vec3::new(diff.x, 0.0, diff.z - 0.15).normalize_or_zero();
            let dir = (horiz_dir * 0.80 + Vec3::new(0.0, 0.60, 0.0)).normalize();

            let mut eff_strength = strength * falloff;

            // Armored bosses resist radial blasts! Each real blast strips 1 armor layer & cushions the knockback.
            if elf.armor > 0 {
                let top = elf.kind.height() - elf.com_y();
                if eff_strength < 2.6 {
                    eff_strength *= 0.36;
                } else {
                    elf.armor -= 1;
                    if elf.armor == 0 {
                        crown_pop_pos = Some((elf.com + Vec3::new(0.0, top * 0.8, 0.0), elf.kind == ElfKind::Colossus));
                        eff_strength *= 0.72;
                    } else {
                        armor_crack_pos = Some(elf.com + Vec3::new(0.0, top * 0.58, 0.0));
                        eff_strength *= 0.36;
                    }
                }
            } else if elf.kind == ElfKind::Heavy && !is_avalanche {
                eff_strength *= 0.74;
            }

            let impulse = dir * eff_strength;
            let high_pt = elf.com + Vec3::new(0.0, elf.com_y() * 0.62, 0.0);
            elf.apply_impulse(impulse, high_pt);
            elf.hit = true;
            if is_avalanche && elf.kind == ElfKind::Heavy {
                elf.crushed_by_avalanche = true;
            }
            // A cracker deep in the crowd is jostled, not lit.
            if elf.kind == ElfKind::Cracker && !elf.cracker_detonated && elf.cracker_fuse.is_none() && shield > 0.4 {
                elf.cracker_fuse = Some(0.14);
            }
            self.impacts += 1;
        }
        if let Some(pos) = armor_crack_pos {
            self.events.push(SimEvent::KingpinArmorCrack { pos });
        }
        if let Some((pos, giant)) = crown_pop_pos {
            self.events.push(SimEvent::KingpinCrownPop { pos, giant });
        }
    }

    pub fn knocked_count(&self) -> usize {
        self.elves.iter().filter(|e| e.knocked || e.removed).count()
    }

    pub fn standing_count(&self) -> usize {
        self.elves.len() - self.knocked_count()
    }

    pub fn knocked_this_roll(&self) -> usize {
        self.standing_at_roll_start.saturating_sub(self.standing_count())
    }

    /// Whether the boss this stage is named for is still on his feet (`false` on boss-less stages).
    pub fn boss_standing(&self) -> bool {
        self.stage
            .boss_kind()
            .is_some_and(|boss| self.elves.iter().any(|e| e.kind == boss && !e.knocked && !e.removed))
    }

    /// Armor layers left on the boss this stage is named for, standing or not (`None` without one).
    pub fn boss_armor(&self) -> Option<u8> {
        let boss = self.stage.boss_kind()?;
        self.elves.iter().find(|e| e.kind == boss).map(|e| e.armor)
    }

    /// A replayed boss round: the boss walks back out with the armor he had left, not a new suit.
    pub fn carry_boss_armor(&mut self, armor: u8) {
        let Some(boss) = self.stage.boss_kind() else { return };
        for elf in self.elves.iter_mut().filter(|e| e.kind == boss) {
            elf.armor = elf.armor.min(armor);
        }
    }

    pub fn compute_roll_style_stats(&self) -> RollStyleStats {
        let mut elf_points = 0u32;
        let mut knocked = 0usize;
        let mut avalanche_crushes = 0u32;
        let mut golden_down = 0u32;
        let mut kingpins_down = 0u32;
        let mut colossus_down = false;

        for (i, elf) in self.elves.iter().enumerate() {
            let was_down = self.knocked_before_roll.get(i).copied().unwrap_or(false);
            let now_down = elf.knocked || elf.removed;
            if !was_down && now_down {
                knocked += 1;
                elf_points += elf.kind.points();
                if elf.is_golden {
                    golden_down += 1;
                }
                match elf.kind {
                    ElfKind::Kingpin => kingpins_down += 1,
                    ElfKind::Colossus => colossus_down = true,
                    _ => {}
                }
                if elf.crushed_by_avalanche {
                    avalanche_crushes += 1;
                }
            }
        }

        let multi_ball_hits = self.balls.iter().filter(|b| b.hit_elf_count > 0).count() as u32;

        RollStyleStats {
            elf_points,
            knocked,
            remaining: self.standing_count(),
            cracker_chains: self.cracker_chains_this_roll,
            bank_shots: self.bank_hits_this_roll,
            multi_ball_hits,
            avalanche_crushes,
            mid_air_power: self.mid_air_power_this_roll,
            kingpins_down,
            colossus_down,
            boss_still_standing: self.boss_standing(),
            fell_out: self.fell_out_this_roll && knocked == 0,
            golden_down,
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        self.aftershock_cooldown = (self.aftershock_cooldown - dt).max(0.0);

        // Living Dodger Elves scurry back and forth on the deck even while aiming!
        self.update_dodger_elves();

        if self.phase == Phase::Aiming {
            return;
        }
        if self.lane_broken {
            self.break_clock += dt;
        }

        let emit_audio = self.phase == Phase::Rolling;
        let sub_dt = dt * 0.5;
        let oil = self.oil;
        let layout = self.layout;
        let snow_mult = self.stage.snow_growth_mult();
        let full_rails = self.stage.has_full_pinball_rails();
        let h_clock = self.hazard_clock();

        for _ in 0..2 {
            // 1. Step every live bowling ball through SMB geometry, camber, seesaws, chasms, wind & ice!
            for b_idx in 0..self.balls.len() {
                let had_impacts = self.balls[b_idx].hit_elf_count > 0;
                if let Some(ev) = step_ball_physics(
                    &mut self.balls[b_idx],
                    sub_dt,
                    had_impacts,
                    oil,
                    layout,
                    &self.ramps,
                    &self.moguls,
                    &self.gaps,
                    &self.surface_zones,
                    &self.wind_zones,
                    &self.rail_segments,
                    full_rails,
                    snow_mult,
                    h_clock,
                ) {
                    if matches!(ev, SimEvent::FallOut { .. }) && b_idx == 0 {
                        self.fell_out_this_roll = true;
                    }
                    if emit_audio {
                        self.events.push(ev);
                    }
                }
            }

            // 2. Ball-ball elastic collisions (for multi-ball splits!)
            self.resolve_ball_ball_collisions();

            // 3. Ball-hazard collisions
            if emit_audio {
                self.resolve_ball_hazards();
            }

            // 4. Ball-elf collisions
            self.resolve_ball_elf_collisions(emit_audio);
            self.step_gravity_wells(sub_dt, emit_audio);

            // 5. Elf rigid-body integration, cracker fuses, elf-elf domino chains, floor/walls!
            self.step_elves(sub_dt);
            // Once the roll is scored the rack is closed: a fuse still burning then would take its
            // elf (and nobody's points) out of the next roll.
            if emit_audio {
                self.tick_cracker_fuses(sub_dt);
            }
            self.resolve_elf_elf_collisions(emit_audio);
            self.resolve_elf_floor_and_walls(sub_dt);
        }

        if self.phase != Phase::Rolling {
            return;
        }

        self.throw_elapsed += dt;
        self.fire_parting_gifts();
        self.update_knocked_flags();

        let all_balls_done = self.balls.iter().all(|b| {
            b.pos.z < self.layout.deck_end_z - 1.8
                || b.vel.length() < 0.30
                || (b.fell_out && b.pos.y < self.layout.deck_y() - 1.9)
        });

        let any_fuse_lit = self.elves.iter().any(|e| !e.removed && e.cracker_fuse.is_some());

        let deck_edge = self.layout.deck_end_z - 1.3;
        let max_deck_lin = self
            .elves
            .iter()
            .filter(|e| !e.removed && e.com.z > deck_edge && (e.hit || e.knocked))
            .map(|e| e.vel.length())
            .fold(0.0_f32, f32::max);
        let max_deck_ang = self
            .elves
            .iter()
            .filter(|e| !e.removed && e.com.z > deck_edge && (e.hit || e.knocked))
            .map(|e| e.ang_vel.length())
            .fold(0.0_f32, f32::max);
        let any_wobbling = self.elves.iter().any(|e| {
            if e.removed || e.knocked || !e.hit || e.com.z <= deck_edge {
                return false;
            }
            let up_y = (e.rot * Vec3::Y).y;
            up_y < 0.992 || e.ang_vel.length() > 0.45
        });

        // A mega rack takes longer to finish falling over than ten pins do.
        let max_roll_time =
            if self.layout.is_sloped() { 6.0 } else { 5.2 } + (self.layout.deck_depth() - 3.0).max(0.0) * 0.45;
        let calm = all_balls_done
            && !any_fuse_lit
            && self.wells.is_empty()
            && max_deck_lin < 0.34
            && max_deck_ang < 0.85
            && !any_wobbling;

        // The time limit is there to end a roll that will not settle, not one whose ball has yet to
        // arrive: a ball still rolling on the lane or the deck with the rack untouched holds the roll
        // open (for so long), and the rack then gets its time to fall over. A ball knocked back past
        // the foul line or clean off the lane is lost, exactly as the aim preview calls it.
        if self.impacts > 0 && self.first_impact_at.is_none() {
            self.first_impact_at = Some(self.throw_elapsed);
        }
        let time_limit = max_roll_time.max(self.first_impact_at.map_or(0.0, |t| t + LATE_BALL_SETTLE));
        let ball_on_its_way = self.impacts == 0
            && self.throw_elapsed <= max_roll_time + LATE_BALL_GRACE
            && self.balls.iter().any(|b| {
                let off_to_the_side = (b.pos.x - self.layout.center_x(b.pos.z)).abs()
                    > self.layout.half_width_at(b.pos.z) + OFF_LANE_MARGIN;
                !b.fell_out
                    && !b.in_gutter
                    && b.pos.z > self.layout.deck_end_z
                    && b.pos.z <= BALL_START_Z + 0.8
                    && !off_to_the_side
                    && b.vel.length() >= 0.30
            });
        let out_of_time = self.throw_elapsed > time_limit && !ball_on_its_way;
        if calm || out_of_time {
            self.settle_timer += dt;
            if self.settle_timer >= 0.40 || (out_of_time && self.throw_elapsed > time_limit + 0.55) {
                self.phase = Phase::Result;
            }
        } else {
            self.settle_timer = 0.0;
        }
    }

    /// Where a still-standing Dodger elf has scurried to at hazard time `clock` (`None` for everyone else).
    fn dodger_x(&self, elf: &ElfPin, clock: f32) -> Option<f32> {
        if elf.removed || elf.hit || elf.knocked || elf.kind != ElfKind::Dodger || elf.dodge_amp <= 0.0 {
            return None;
        }
        let deck_x = self.layout.pin_deck_x();
        let max_offset = self.layout.half_width_at(elf.home_pos.z) - 0.14;
        let offset = (clock * elf.dodge_speed + elf.idle_phase).sin() * elf.dodge_amp;
        Some((elf.home_pos.x + offset).clamp(deck_x - max_offset, deck_x + max_offset))
    }

    fn update_dodger_elves(&mut self) {
        let clock = self.hazard_clock();
        for i in 0..self.elves.len() {
            if let Some(x) = self.dodger_x(&self.elves[i], clock) {
                self.elves[i].com.x = x;
            }
        }
    }

    /// Open singularities drag every unarmored elf in reach into a heap, then collapse with a bang.
    fn step_gravity_wells(&mut self, dt: f32, emit_events: bool) {
        if self.wells.is_empty() {
            return;
        }
        let mut collapsed = Vec::new();
        for well in &mut self.wells {
            well.age += dt;
            for elf in &mut self.elves {
                if elf.removed || elf.armor > 0 {
                    continue;
                }
                let to_well = well.pos - elf.com;
                let dist = to_well.length();
                if dist > well.radius || dist < 1e-3 {
                    continue;
                }
                let grip = match elf.kind {
                    ElfKind::Heavy => 0.60,
                    ElfKind::Kingpin => 0.45,
                    ElfKind::Colossus => 0.30,
                    _ => 1.0,
                };
                let dir = to_well / dist;
                let swirl = Vec3::new(-dir.z, 0.0, dir.x);
                let pull = 26.0 * (1.0 - 0.55 * dist / well.radius) * grip;
                elf.vel += (dir * pull + swirl * (pull * 0.30) + Vec3::Y * (GRAVITY * 0.85 * grip)) * dt;
                // Damped so the rack spirals in instead of going into orbit.
                elf.vel *= (1.0 - 2.2 * dt).max(0.0);
                elf.ang_vel += swirl * (6.0 * grip * dt);
                elf.hit = true;
            }
            if well.age >= well.duration {
                collapsed.push(*well);
            }
        }
        self.wells.retain(|w| w.age < w.duration);

        let blast_scale = self.perks.blast_scale();
        for well in collapsed {
            let radius = well.radius * 0.85;
            self.apply_radial_blast(well.pos, radius, 9.5 * blast_scale, false);
            if emit_events {
                self.events
                    .push(SimEvent::GravityWellCollapsed { pos: well.pos, radius });
            }
        }
    }

    /// Parting Gift perk: a thrown ball that rolls off the back of the deck blows up the back rows.
    fn fire_parting_gifts(&mut self) {
        let level = self.perks.parting_gift_level();
        if level == 0 {
            return;
        }
        let blast_scale = self.perks.blast_scale();
        let deck_end_z = self.layout.deck_end_z;
        let deck_y = self.layout.deck_y();
        let mut gifts = Vec::new();
        for ball in &mut self.balls {
            if ball.parting_done || ball.is_helper || ball.fell_out || ball.in_gutter || ball.pos.z >= deck_end_z {
                continue;
            }
            ball.parting_done = true;
            gifts.push(Vec3::new(ball.pos.x, deck_y + 0.3, deck_end_z + 0.3));
        }
        for pos in gifts {
            let radius = (1.35 + 0.30 * level as f32) * blast_scale;
            self.apply_radial_blast(pos, radius, 8.5 * blast_scale, false);
            self.events.push(SimEvent::PartingGift { pos, radius });
        }
    }

    fn resolve_ball_ball_collisions(&mut self) {
        let n = self.balls.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let (left, right) = self.balls.split_at_mut(j);
                let a = &mut left[i];
                let b = &mut right[0];
                let diff = b.pos - a.pos;
                let min_d = a.radius + b.radius;
                let d2 = diff.length_squared();
                if d2 >= min_d * min_d || d2 < 1e-8 {
                    continue;
                }
                let dist = d2.sqrt();
                let normal = diff / dist;
                let pen = min_d - dist;
                let inv_sum = a.inv_mass() + b.inv_mass();
                a.pos -= normal * (pen * (a.inv_mass() / inv_sum));
                b.pos += normal * (pen * (b.inv_mass() / inv_sum));

                let vn = (b.vel - a.vel).dot(normal);
                if vn < 0.0 {
                    let j_mag = -(1.0 + 0.78) * vn / inv_sum;
                    a.vel -= normal * (j_mag * a.inv_mass());
                    b.vel += normal * (j_mag * b.inv_mass());
                }
            }
        }
    }

    fn resolve_ball_hazards(&mut self) {
        let clock = self.hazard_clock();
        for b_idx in 0..self.balls.len() {
            if self.balls[b_idx].in_gutter || self.balls[b_idx].fell_out {
                continue;
            }
            // A ball without a pad-memory row (never the case after `launch`) simply forgets its pads.
            let mut no_memory = Vec::new();
            let used = match self.boost_used.get_mut(b_idx) {
                Some(row) => row,
                None => {
                    no_memory.resize(self.hazards.len(), false);
                    &mut no_memory
                }
            };
            collide_ball_with_hazards(
                &mut self.balls[b_idx],
                &self.hazards,
                &self.layout,
                &self.moguls,
                clock,
                used,
                &mut self.events,
            );
        }
    }

    fn resolve_ball_elf_collisions(&mut self, emit_events: bool) {
        let mut aftershock_centers: Vec<Vec3> = Vec::new();
        let aftershock_lvl = self.perks.aftershock_level();

        for b_idx in 0..self.balls.len() {
            if self.balls[b_idx].fell_out {
                continue;
            }
            let ball_inv_m = self.balls[b_idx].inv_mass();
            let ball_inv_i = self.balls[b_idx].inv_inertia();
            let ball_kind = self.balls[b_idx].kind;
            let ball_radius = self.balls[b_idx].radius;
            let ball_is_big_avalanche =
                ball_kind == BallKind::Avalanche && ball_radius >= self.balls[b_idx].base_radius * 1.16;
            // An inflated Jumbo Jingle hits bosses as hard as a full-grown Avalanche does.
            let ball_is_crusher = ball_is_big_avalanche
                || (ball_kind == BallKind::JumboJingle && ball_radius >= self.balls[b_idx].base_radius * 1.8);
            let ball_banked = self.balls[b_idx].banked_off_rail;
            let growth_per_hit = self.perks.growth_per_hit();

            for elf in &mut self.elves {
                if elf.removed {
                    continue;
                }
                let ball = &mut self.balls[b_idx];
                let far = ball.radius + elf.reach();
                if (elf.com - ball.pos).length_squared() > far * far {
                    continue;
                }
                let (seg_a, seg_b) = elf.capsule_segment();
                let closest = closest_point_on_segment(ball.pos, seg_a, seg_b);
                let diff = closest - ball.pos;
                let dist_sq = diff.length_squared();
                let min_dist = ball.radius + elf.radius();
                if dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
                    continue;
                }

                let dist = dist_sq.sqrt();
                let normal = diff / dist;
                let penetration = min_dist - dist;

                let elf_inv_m = elf.inv_mass();
                let inv_mass_sum = ball_inv_m + elf_inv_m;
                ball.pos -= normal * (penetration * (ball_inv_m / inv_mass_sum));
                elf.com += normal * (penetration * (elf_inv_m / inv_mass_sum));

                let contact_pt = ball.pos + normal * (ball.radius - penetration * 0.5);
                let r_ball = contact_pt - ball.pos;
                let r_elf = contact_pt - elf.com;

                let v_ball = ball.vel + ball.ang_vel.cross(r_ball);
                let v_elf = elf.velocity_at(contact_pt);
                let rel_vel = v_elf - v_ball;
                let vn = rel_vel.dot(normal);
                if vn > 0.0 {
                    continue;
                }

                let inv_i_elf = elf.world_inv_inertia();
                let ang_term_ball = (r_ball.cross(normal) * ball_inv_i).cross(r_ball).dot(normal);
                let ang_term_elf = (inv_i_elf * r_elf.cross(normal)).cross(r_elf).dot(normal);

                let restitution = if ball_kind == BallKind::StarPinball { 0.70 } else { 0.60 };
                let denom = inv_mass_sum + ang_term_ball + ang_term_elf;
                let j_mag = -(1.0 + restitution) * vn / denom.max(1e-5);
                let j_normal = normal * j_mag;

                let tangent_vel = rel_vel - normal * vn;
                let t_speed = tangent_vel.length();
                let j_friction = if t_speed > 1e-4 {
                    let t_dir = tangent_vel / t_speed;
                    let t_ang_ball = (r_ball.cross(t_dir) * ball_inv_i).cross(r_ball).dot(t_dir);
                    let t_ang_elf = (inv_i_elf * r_elf.cross(t_dir)).cross(r_elf).dot(t_dir);
                    let jt = (-t_speed / (inv_mass_sum + t_ang_ball + t_ang_elf).max(1e-5))
                        .clamp(-0.28 * j_mag, 0.28 * j_mag);
                    t_dir * jt
                } else {
                    Vec3::ZERO
                };

                let mut total_j = j_normal + j_friction;

                // Bosses wear armor (Kingpin x2, Colossus x5)! Each solid hit cracks a layer, the last pops the Crown!
                let hit_strength = (-vn).min(18.0);
                if elf.armor > 0 && hit_strength > 2.4 {
                    let armor_break = if ball_is_crusher && hit_strength > 11.5 { 2 } else { 1 };
                    elf.armor = elf.armor.saturating_sub(armor_break);
                    let top = elf.kind.height() - elf.com_y();
                    if elf.armor == 0 {
                        if emit_events {
                            self.events.push(SimEvent::KingpinCrownPop {
                                pos: elf.com + Vec3::new(0.0, top * 0.8, 0.0),
                                giant: elf.kind == ElfKind::Colossus,
                            });
                        }
                        if !ball_is_crusher && hit_strength < 11.0 {
                            total_j *= 0.62;
                        }
                    } else {
                        if emit_events {
                            self.events.push(SimEvent::KingpinArmorCrack {
                                pos: elf.com + Vec3::new(0.0, top * 0.58, 0.0),
                            });
                        }
                        total_j *= 0.42;
                    }
                }

                // Avalanche snowball crushes Heavy Bakers with bonus plow-through momentum!
                if ball_is_big_avalanche && elf.kind == ElfKind::Heavy {
                    total_j *= 1.32;
                    elf.crushed_by_avalanche = true;
                }

                ball.vel -= total_j * ball_inv_m;
                ball.ang_vel -= r_ball.cross(total_j) * ball_inv_i * 0.45;
                elf.apply_impulse(total_j, contact_pt);

                if ball_banked && !elf.banked_hit {
                    elf.banked_hit = true;
                    self.bank_hits_this_roll += 1;
                }

                // Cracker Elf fuse lights up on impact!
                if elf.kind == ElfKind::Cracker
                    && !elf.cracker_detonated
                    && elf.cracker_fuse.is_none()
                    && hit_strength > 1.6
                {
                    elf.cracker_fuse = Some(0.14);
                }

                // Snowball Effect perk: every new elf a ball touches makes it bigger.
                if growth_per_hit > 0.0 && !elf.fed_snowball {
                    elf.fed_snowball = true;
                    ball.grow_by(1.0 + growth_per_hit);
                }

                elf.hit = true;
                ball.hit_elf_count += 1;
                self.impacts += 1;

                if aftershock_lvl > 0 && self.aftershock_cooldown <= 0.0 && hit_strength > 3.6 {
                    aftershock_centers.push(elf.com);
                    self.aftershock_cooldown = 0.28;
                }

                if emit_events && hit_strength > 0.4 {
                    self.events.push(SimEvent::BallElfHit {
                        intensity: (hit_strength / 12.0).clamp(0.15, 1.0),
                        elf_id: elf.id,
                        elf_kind: elf.kind,
                    });
                }
            }
        }

        for center in aftershock_centers {
            let r = 0.95 + 0.18 * (aftershock_lvl as f32);
            let s = 3.2 + 1.1 * (aftershock_lvl as f32);
            self.apply_radial_blast(center, r, s, false);
        }
    }

    fn tick_cracker_fuses(&mut self, dt: f32) {
        let mut detonations = Vec::new();
        for elf in &mut self.elves {
            if elf.removed || elf.cracker_detonated {
                continue;
            }
            if let Some(ref mut fuse) = elf.cracker_fuse {
                *fuse -= dt;
                if *fuse <= 0.0 {
                    elf.cracker_fuse = None;
                    elf.cracker_detonated = true;
                    elf.knocked = true;
                    detonations.push(elf.com);
                }
            }
        }

        let blast_scale = self.perks.blast_scale();
        let rack_scale = if self.elves.len() > CROWD_RACK {
            1.0
        } else {
            SMALL_RACK_CRACKER
        };
        for pos in detonations {
            self.cracker_chains_this_roll += 1;
            let radius = 1.32 * blast_scale;
            self.apply_radial_blast(pos, radius, 9.0 * blast_scale * rack_scale, false);
            self.events.push(SimEvent::CrackerExploded { pos, radius });
        }
    }

    fn step_elves(&mut self, dt: f32) {
        for elf in &mut self.elves {
            if elf.removed || (!elf.hit && !elf.knocked) {
                continue;
            }
            elf.vel.y -= GRAVITY * dt;
            elf.com += elf.vel * dt;

            // However absurd the perk stack, nobody leaves the county.
            elf.vel = elf.vel.clamp_length_max(MAX_ELF_SPEED);

            let air_lin = (1.0 - 0.16 * dt).max(0.0);
            let air_ang = (1.0 - 0.30 * dt).max(0.0);
            elf.vel *= air_lin;
            elf.ang_vel *= air_ang;

            let ang_speed = elf.ang_vel.length();
            if ang_speed > 1e-5 {
                let capped = ang_speed.min(28.0);
                let axis = elf.ang_vel / ang_speed;
                let dq = Quat::from_axis_angle(axis, capped * dt);
                elf.rot = (dq * elf.rot).normalize();
            }
        }
    }

    fn resolve_elf_elf_collisions(&mut self, emit_events: bool) {
        let n = self.elves.len();
        let chain_mult = self.perks.elf_chain_mult();

        for i in 0..n {
            for j in (i + 1)..n {
                let (left, right) = self.elves.split_at_mut(j);
                let a = &mut left[i];
                let b = &mut right[0];
                if a.removed || b.removed || (!a.hit && !a.knocked && !b.hit && !b.knocked) {
                    continue;
                }

                let far = a.reach() + b.reach();
                if (a.com - b.com).length_squared() > far * far {
                    continue;
                }

                let min_dist = (a.radius() + b.radius()) * 1.02;
                let (a0, a1) = a.capsule_segment();
                let (b0, b1) = b.capsule_segment();
                let (ca, cb) = closest_points_between_segments(a0, a1, b0, b1);
                let diff = cb - ca;
                let dist_sq = diff.length_squared();
                if dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
                    continue;
                }

                let dist = dist_sq.sqrt();
                let normal = diff / dist;
                let pen = min_dist - dist;

                let inv_a = a.inv_mass();
                let inv_b = b.inv_mass();
                let inv_sum = inv_a + inv_b;
                a.com -= normal * (pen * (inv_a / inv_sum));
                b.com += normal * (pen * (inv_b / inv_sum));

                let contact = (ca + cb) * 0.5;
                let ra = contact - a.com;
                let rb = contact - b.com;
                let rel_vel = b.velocity_at(contact) - a.velocity_at(contact);
                let vn = rel_vel.dot(normal);
                if vn > 0.0 {
                    continue;
                }

                let inv_ia = a.world_inv_inertia();
                let inv_ib = b.world_inv_inertia();
                let ang_a = (inv_ia * ra.cross(normal)).cross(ra).dot(normal);
                let ang_b = (inv_ib * rb.cross(normal)).cross(rb).dot(normal);
                let denom = inv_sum + ang_a + ang_b;
                let restitution = 0.52;
                let j_mag = (-(1.0 + restitution) * vn / denom.max(1e-5)) * chain_mult;
                let j_vec = normal * j_mag;

                a.apply_impulse(-j_vec, contact);
                b.apply_impulse(j_vec, contact);
                a.hit = true;
                b.hit = true;

                if a.kind == ElfKind::Cracker && !a.cracker_detonated && a.cracker_fuse.is_none() && (-vn) > 1.25 {
                    a.cracker_fuse = Some(0.15);
                }
                if b.kind == ElfKind::Cracker && !b.cracker_detonated && b.cracker_fuse.is_none() && (-vn) > 1.25 {
                    b.cracker_fuse = Some(0.15);
                }

                let impact = (-vn).min(14.0);
                if emit_events && impact > 0.45 {
                    self.events.push(SimEvent::ElfElfHit {
                        intensity: (impact / 10.0).clamp(0.12, 0.95),
                    });
                }
            }
        }
    }

    fn resolve_elf_floor_and_walls(&mut self, dt: f32) {
        let deck_y = self.layout.deck_y();
        let yonder_y = self.layout.yonder_floor_y();
        let crowd = self.elves.len() > CROWD_RACK;

        for elf in &mut self.elves {
            if elf.removed || (!elf.hit && !elf.knocked) {
                continue;
            }

            let up = elf.rot * Vec3::Y;
            let com_y = elf.com_y();
            let rad = elf.radius();
            let base_pt = elf.com - up * com_y;
            let head_pt = elf.com + up * (elf.kind.height() - com_y);

            let local_x = elf.com.x - self.layout.center_x(elf.com.z);
            let deck_half_w = if self.layout.sky_edges {
                self.layout.half_width_at(elf.com.z) + 0.08
            } else {
                PIT_HALF_WIDTH
            };
            let on_deck = !self.lane_broken && elf.com.z >= self.layout.deck_end_z && local_x.abs() <= deck_half_w;
            let floor_y = if on_deck { deck_y } else { yonder_y };

            let samples = [(base_pt, 0.015_f32), (head_pt, rad * 0.85), (elf.com, rad * 0.92)];

            for (pt, margin) in samples {
                let min_y = floor_y + margin;
                if pt.y < min_y {
                    let pen = min_y - pt.y;
                    elf.com.y += pen;
                    let v_pt = elf.velocity_at(pt);
                    if v_pt.y < 0.0 {
                        let r = pt - elf.com;
                        let n = Vec3::Y;
                        let inv_i = elf.world_inv_inertia();
                        let ang_term = (inv_i * r.cross(n)).cross(r).dot(n);
                        let e = if v_pt.y.abs() < 0.8 { 0.05 } else { 0.22 };
                        let jn = -(1.0 + e) * v_pt.y / (elf.inv_mass() + ang_term).max(1e-5);
                        elf.apply_impulse(n * jn, pt);

                        let vt = Vec3::new(v_pt.x, 0.0, v_pt.z);
                        let vt_len = vt.length();
                        if vt_len > 1e-4 {
                            let t_dir = vt / vt_len;
                            let t_ang = (inv_i * r.cross(t_dir)).cross(r).dot(t_dir);
                            let mu = if on_deck { 0.60 } else { 0.42 };
                            let jt = (-vt_len / (elf.inv_mass() + t_ang).max(1e-5)).clamp(-mu * jn, mu * jn);
                            elf.apply_impulse(t_dir * jt, pt);
                        }
                    }
                }
            }

            // Righting torque for lightly nudged standing elves (Heavies and Kingpin stand very firm!)
            let tilt_cos = up.y;
            let righting_threshold = match elf.kind {
                // Out of his armor the Colossus is top-heavy; in it he will not be tipped.
                ElfKind::Colossus if elf.armor == 0 => 0.90,
                ElfKind::Kingpin | ElfKind::Colossus => 0.64,
                ElfKind::Heavy => 0.68,
                _ => 0.82,
            };
            if !elf.knocked && on_deck && tilt_cos > righting_threshold && base_pt.y < deck_y + 0.10 {
                let axis = up.cross(Vec3::Y);
                let strength = match elf.kind {
                    ElfKind::Colossus if elf.armor == 0 => 9.0,
                    ElfKind::Kingpin | ElfKind::Colossus => 20.0,
                    ElfKind::Heavy => 17.0,
                    _ if crowd => 12.5,
                    _ => 12.5 * SMALL_RACK_FOOTING,
                };
                // Elves plant their feet: the righting torque holds its full strength at any lean
                // instead of fading with it, as a flat pair of boots does. (Fading with the lean it
                // is weaker than gravity at every angle, and an elf that is so much as brushed
                // always ends up on its back.) A shove that does not tip an elf past its threshold
                // dies there rather than dominoing through the rack.
                let axis = axis / axis.length().max(0.05);
                elf.ang_vel += axis * (strength * dt);
                elf.ang_vel *= (1.0 - 2.8 * dt).max(0.0);
                elf.vel.x *= (1.0 - 3.2 * dt).max(0.0);
                elf.vel.z *= (1.0 - 3.2 * dt).max(0.0);
            }

            if elf.com.y <= floor_y + rad * 1.15 && elf.vel.length() < 0.16 && elf.ang_vel.length() < 0.35 {
                elf.vel *= (1.0 - 6.0 * dt).max(0.0);
                elf.ang_vel *= (1.0 - 6.0 * dt).max(0.0);
            }
        }
    }

    fn update_knocked_flags(&mut self) {
        let deck_y = self.layout.deck_y();
        let mut bosses_down: Vec<(Vec3, bool)> = Vec::new();
        let popcorn_every = self.perks.popcorn_every();
        let mut pops: Vec<Vec3> = Vec::new();

        for elf in &mut self.elves {
            if elf.removed || elf.knocked {
                continue;
            }
            let up_y = (elf.rot * Vec3::Y).y;
            let local_x = elf.com.x - self.layout.center_x(elf.com.z);
            let deck_half_w = if self.layout.sky_edges {
                self.layout.half_width_at(elf.com.z) + 0.10
            } else {
                PIT_HALF_WIDTH
            };
            let off_deck = elf.com.z < self.layout.deck_end_z - 0.12 || local_x.abs() > deck_half_w;
            let displaced = Vec3::new(elf.com.x - elf.home_pos.x, 0.0, elf.com.z - elf.home_pos.z).length() > 0.86;
            let tipped = up_y < 0.48 || elf.com.y < deck_y + elf.radius() * 1.08;
            if tipped || off_deck || displaced {
                elf.knocked = true;
                if elf.kind.is_boss() {
                    bosses_down.push((elf.com, elf.kind == ElfKind::Colossus));
                }
                if let Some(every) = popcorn_every {
                    self.popcorn_counter += 1;
                    if self.popcorn_counter.is_multiple_of(every) {
                        pops.push(elf.com);
                    }
                }
            }
        }
        for (pos, giant) in bosses_down {
            self.events.push(SimEvent::KingpinDown { pos, giant });
        }
        // Popcorn Rack perk: every Nth elf to go down pops, which knocks down more, which pop...
        let blast_scale = self.perks.blast_scale();
        for pos in pops {
            let radius = 0.80 * blast_scale;
            self.apply_radial_blast(pos, radius, 5.2 * blast_scale, false);
            self.events.push(SimEvent::PopcornPop { pos, radius });
        }
    }

    /// Aim guide: exactly where this throw goes if it is launched right now.
    ///
    /// It runs the same ball physics as a real roll, at the same step size and against the same
    /// live hazard clock (bumpers, gates, pads, wind gusts, seesaw), so the line and the roll cannot
    /// disagree. It follows the ball the whole way down the lane and stops at the first elf it
    /// would touch, or wherever the throw is lost. Only the 5th-tap mid-roll power is not predicted.
    pub fn preview_trajectory(&self, cmd: ThrowCommand) -> AimPreview {
        const STEP_DT: f32 = 1.0 / 120.0;
        const MAX_STEPS: usize = 540; // 4.5 s: longer than the slowest throw needs to reach the rack
        const DASH_SPACING: f32 = 0.40;
        const LIFT: f32 = 0.03;

        let mut ball = Ball::from_throw(cmd, self.selected_ball, &self.perks, self.stage);
        // Nothing can be hit before the ball is level with the front-most elf: on a 200-elf rack
        // that skips nearly every capsule test.
        let rack_front_z = self
            .elves
            .iter()
            .filter(|e| !e.removed)
            .map(|e| e.com.z + e.reach())
            .fold(f32::MIN, f32::max);
        let full_rails = self.stage.has_full_pinball_rails();
        let snow_mult = self.stage.snow_growth_mult();
        let mut pads_used = vec![false; self.hazards.len()];
        let mut events = Vec::new();

        let foot = |b: &Ball| b.pos - Vec3::Y * (b.radius - LIFT);
        let mut points = vec![foot(&ball)];
        let mut bounces = Vec::new();
        let mut since_dash = 0.0;
        let mut end = AimPreviewEnd::Undecided;

        // Advance the clock exactly as `step` does, so even long pinball rallies stay bit-identical.
        let mut elapsed = self.elapsed;
        let mut steps = 0;
        'roll: for _ in 0..MAX_STEPS {
            steps += 1;
            elapsed += STEP_DT;
            let clock = elapsed * self.hazard_speed_mult;
            for _ in 0..2 {
                let before = ball.pos;
                let lane_event = step_ball_physics(
                    &mut ball,
                    STEP_DT * 0.5,
                    false,
                    self.oil,
                    self.layout,
                    &self.ramps,
                    &self.moguls,
                    &self.gaps,
                    &self.surface_zones,
                    &self.wind_zones,
                    &self.rail_segments,
                    full_rails,
                    snow_mult,
                    clock,
                );
                events.extend(lane_event);
                if !ball.in_gutter && !ball.fell_out {
                    collide_ball_with_hazards(
                        &mut ball,
                        &self.hazards,
                        &self.layout,
                        &self.moguls,
                        clock,
                        &mut pads_used,
                        &mut events,
                    );
                }
                for ev in events.drain(..) {
                    if matches!(
                        ev,
                        SimEvent::BumperHit { .. } | SimEvent::RailBank { .. } | SimEvent::EdgeSave { .. }
                    ) {
                        bounces.push(foot(&ball));
                    }
                }

                since_dash += Vec3::new(ball.pos.x - before.x, 0.0, ball.pos.z - before.z).length();
                if since_dash >= DASH_SPACING {
                    since_dash = 0.0;
                    points.push(foot(&ball));
                }

                // A ball that has dropped off the lane no longer touches anyone, exactly as in the roll.
                let near_rack = !ball.fell_out && ball.pos.z - ball.radius <= rack_front_z;
                let hits_elf = near_rack
                    && self.elves.iter().any(|elf| {
                        if elf.removed {
                            return false;
                        }
                        let far = ball.radius + elf.reach() + elf.dodge_amp;
                        if (elf.com - ball.pos).length_squared() > far * far {
                            return false;
                        }
                        // Dodgers are followed to where they will be when the ball arrives.
                        let dodge = self.dodger_x(elf, clock).map_or(0.0, |x| x - elf.com.x);
                        let from_elf = ball.pos - Vec3::X * dodge;
                        let (seg_a, seg_b) = elf.capsule_segment();
                        let reach = ball.radius + elf.radius();
                        let to_elf = closest_point_on_segment(from_elf, seg_a, seg_b) - from_elf;
                        // Touching while already moving apart is not a hit, exactly as in the roll.
                        to_elf.length_squared() < reach * reach && ball.vel.dot(to_elf) >= 0.0
                    });
                end = if hits_elf {
                    AimPreviewEnd::ElfImpact
                } else if ball.fell_out {
                    AimPreviewEnd::FellOut
                } else if ball.in_gutter {
                    AimPreviewEnd::Gutter
                } else if ball.pos.z < self.layout.deck_end_z
                    || ball.pos.z > BALL_START_Z + 0.8
                    || ball.vel.length() < 0.4
                    || (ball.pos.x - self.layout.center_x(ball.pos.z)).abs()
                        > self.layout.half_width_at(ball.pos.z) + OFF_LANE_MARGIN
                {
                    AimPreviewEnd::Missed
                } else {
                    continue;
                };
                break 'roll;
            }
        }

        // Always finish on the ball's true last position so the end marker never falls short.
        let last = foot(&ball);
        if points.last().is_none_or(|p| p.distance(last) > 0.05) {
            points.push(last);
        }
        AimPreview {
            points,
            bounces,
            end,
            duration: steps as f32 * STEP_DT,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_ball_physics(
    ball: &mut Ball,
    dt: f32,
    had_impacts: bool,
    oil: OilProfile,
    layout: LaneLayout,
    ramps: &[LaneRamp],
    moguls: &[MogulBump],
    gaps: &[TrackGap],
    surface_zones: &[SurfaceZone],
    wind_zones: &[WindZone],
    rail_segments: &[RailSegment],
    full_rails: bool,
    snow_growth_mult: f32,
    clock: f32,
) -> Option<SimEvent> {
    let mut event: Option<SimEvent> = None;
    let prev_pos = ball.pos;

    ball.vel.y -= GRAVITY * dt;

    // Crosswind gusts push lighter balls harder than heavy Avalanche snowballs!
    if !ball.in_gutter && !ball.fell_out && ball.pos.z > layout.deck_end_z {
        let mass_factor = (BALL_MASS / ball.mass).clamp(0.42, 1.35);
        for wz in wind_zones {
            let fx = wz.force_x(ball.pos.z, clock);
            if fx.abs() > 1e-4 {
                ball.vel.x += fx * mass_factor * dt;
            }
        }
    }

    ball.pos += ball.vel * dt;

    let lane_cx = layout.center_x(ball.pos.z);
    let local_x = ball.pos.x - lane_cx;
    let over_yonder = ball.pos.z < layout.deck_end_z;
    let half_w = layout.half_width_at(ball.pos.z);

    if ball.fell_out {
        let floor_y = layout.yonder_floor_y() + ball.radius;
        if ball.pos.y <= floor_y {
            ball.pos.y = floor_y;
            if ball.vel.y < 0.0 {
                ball.vel.y = (-ball.vel.y * 0.22).max(0.0);
            }
            ball.vel.x *= (1.0 - 2.4 * dt).max(0.0);
            ball.vel.z *= (1.0 - 2.4 * dt).max(0.0);
        }
        let ang_speed = ball.ang_vel.length();
        if ang_speed > 1e-5 {
            let axis = ball.ang_vel / ang_speed;
            let dq = Quat::from_axis_angle(axis, ang_speed.min(60.0) * dt);
            ball.rot = (dq * ball.rot).normalize();
        }
        return None;
    }

    let (base_y, base_dh_dx, base_dh_dz) = if over_yonder {
        (layout.yonder_floor_y(), 0.0, 0.0)
    } else {
        layout.sample_surface_at(ball.pos.x, ball.pos.z, moguls, clock)
    };

    // Check if the ball is currently over an abyss chasm or twin-bridge center void!
    let over_gap = !over_yonder && gaps.iter().any(|g| g.contains(local_x, ball.pos.z));

    // Launch ramps!
    let mut ramp_hit: Option<(usize, f32, f32)> = None;
    if !ball.in_gutter && !over_yonder && !over_gap {
        for (idx, r) in ramps.iter().enumerate() {
            if let Some((ry, r_dz)) = r.surface_y_and_slope(&layout, ball.pos.x, ball.pos.z) {
                ramp_hit = Some((idx, base_y + ry, base_dh_dz + r_dz));
                break;
            }
        }
    }

    if let Some(prev_idx) = ball.on_ramp_idx {
        let exited = ramp_hit.is_none_or(|(idx, _, _)| idx != prev_idx);
        if exited {
            if let Some(ramp) = ramps.get(prev_idx)
                && ball.pos.z < ramp.z_end + 0.08
                && ball.vel.z < -2.2
            {
                let slope_up = 2.0 * ramp.height / ramp.length();
                let launch_vy = ((-ball.vel.z) * slope_up * 0.78).clamp(0.8, 3.8);
                ball.vel.y = ball.vel.y.max(launch_vy);
                ball.grounded = false;
                event = Some(SimEvent::RampLaunch { pos: ball.pos });
            }
            ball.on_ramp_idx = None;
        }
    }

    // Outer edge: Tactical Partial Rails -> Edge-Save Shield -> Sky-Edge FALL OUT or Gutter!
    if !over_yonder && ball.pos.z < 0.4 && ball.pos.z > layout.deck_end_z && !ball.in_gutter {
        let on_lane_height = ball.pos.y <= base_y + ball.radius + 0.30;
        let side = if local_x >= 0.0 { 1.0_f32 } else { -1.0_f32 };
        let guarded_by_rail = full_rails || rail_segments.iter().any(|r| r.guards(ball.pos.z, side));

        if guarded_by_rail {
            let max_x = half_w - ball.radius * 0.90;
            if local_x.abs() > max_x && on_lane_height {
                ball.pos.x = lane_cx + side * max_x;
                let slope_x = layout.center_dx_dz(ball.pos.z);
                let vn = ball.vel.x * side - ball.vel.z * slope_x * side;
                if vn > 0.0 {
                    let bounce_rest = if ball.kind == BallKind::StarPinball { 0.96 } else { 0.88 };
                    ball.vel.x -= side * (1.0 + bounce_rest) * vn;
                    ball.vel.z = (ball.vel.z - 0.30).min(ball.vel.z);
                    ball.banked_off_rail = true;
                    event = Some(SimEvent::RailBank {
                        intensity: (vn / 6.0).clamp(0.3, 1.0),
                        pos: ball.pos,
                    });
                }
            }
        } else if ball.edge_saves_left > 0 && !over_gap && local_x.abs() > half_w - ball.radius * 0.55 && on_lane_height
        {
            let slope_x = layout.center_dx_dz(ball.pos.z);
            let vn = ball.vel.x * side - ball.vel.z * slope_x * side;
            if vn > 0.15 {
                ball.edge_saves_left -= 1;
                ball.pos.x = lane_cx + side * (half_w - ball.radius * 0.62);
                ball.vel.x -= side * 1.85 * vn;
                ball.vel.x -= side * 0.85; // crisp inward nudge off the cliff!
                ball.banked_off_rail = true;
                event = Some(SimEvent::EdgeSave { pos: ball.pos });
            }
        } else if !had_impacts && local_x.abs() > half_w + 0.04 && on_lane_height {
            if layout.sky_edges {
                if local_x.abs() > half_w + ball.radius * 0.42 {
                    ball.fell_out = true;
                    ball.grounded = false;
                    ball.vel.x += side * 0.65;
                    event = Some(SimEvent::FallOut { pos: ball.pos });
                }
            } else {
                ball.in_gutter = true;
                ball.gutter_side = side;
                event = Some(SimEvent::GutterEntered);
            }
        }
    }

    // If over an open chasm/center void and dropping below deck height -> FALL OUT!
    if over_gap && !ball.fell_out {
        ball.grounded = false;
        if ball.pos.y < base_y + ball.radius - 0.04 {
            ball.fell_out = true;
            event = Some(SimEvent::FallOut { pos: ball.pos });
        }
    } else if ball.in_gutter && !over_yonder {
        let gutter_y = base_y - 0.065;
        let floor_y = gutter_y + ball.radius;
        if ball.pos.y <= floor_y {
            ball.pos.y = floor_y;
            if ball.vel.y < 0.0 {
                ball.vel.y = 0.0;
            }
            ball.grounded = true;
        }
        let target_x = lane_cx + ball.gutter_side * (half_w + (GUTTER_CENTER_X - LANE_HALF_WIDTH));
        let dx = target_x - ball.pos.x;
        let gutter_vx = layout.center_dx_dz(ball.pos.z) * ball.vel.z;
        ball.vel.x += (dx * 34.0 - (ball.vel.x - gutter_vx) * 9.0) * dt;
        ball.vel.z += -GRAVITY * base_dh_dz * dt;
        ball.vel.z *= (1.0 - 0.16 * dt).max(0.0);
        ball.ang_vel.x = ball.vel.z / ball.radius;
        ball.ang_vel.z *= (1.0 - 6.0 * dt).max(0.0);
    } else if !ball.fell_out {
        let (surf_y, surf_dh_dx, surf_dh_dz, on_ramp) = if let Some((idx, ry, r_dz)) = ramp_hit {
            (ry, base_dh_dx, r_dz, Some(idx))
        } else {
            (base_y, base_dh_dx, base_dh_dz, None)
        };
        let surf_normal = Vec3::new(-surf_dh_dx, 1.0, -surf_dh_dz).normalize();
        let floor_y = surf_y + ball.radius;

        // Only collide with the lane deck if still horizontally supported (or past deck_end_z onto yonder floor)
        let supported = over_yonder || !layout.sky_edges || local_x.abs() <= half_w + ball.radius * 0.42;

        if supported && ball.pos.y <= floor_y {
            let impact_v = -ball.vel.dot(surf_normal);
            ball.pos.y = floor_y;
            if impact_v > 0.0 {
                let restitution = if on_ramp.is_some() {
                    0.02
                } else if over_yonder {
                    0.26
                } else if impact_v < 0.75 {
                    0.0
                } else {
                    0.18
                };
                ball.vel += surf_normal * ((1.0 + restitution) * impact_v);
                if impact_v > 0.65 && !ball.grounded && on_ramp.is_none() && event.is_none() {
                    event = Some(SimEvent::BallLanded {
                        intensity: (impact_v / 5.5).clamp(0.2, 1.0),
                    });
                }
            }
            ball.grounded = true;
            ball.on_ramp_idx = on_ramp;

            // Slope, camber, half-pipe, convex spine, seesaw & mogul gravity projection!
            if surf_dh_dx.abs() > 1e-4 || surf_dh_dz.abs() > 1e-4 {
                let grav_vec = Vec3::new(0.0, -GRAVITY, 0.0);
                let tangent_g = grav_vec - surf_normal * grav_vec.dot(surf_normal);
                ball.vel += tangent_g * dt;
            }

            // Avalanche Snowball Growth while rolling on the lane!
            if ball.kind == BallKind::Avalanche && !over_yonder {
                let step_dist = Vec3::new(ball.pos.x - prev_pos.x, 0.0, ball.pos.z - prev_pos.z).length();
                ball.growth_dist += step_dist * snow_growth_mult;
                let grow_t = (ball.growth_dist / 14.5).clamp(0.0, 1.0);
                let target_r = ball.base_radius * (1.0 + 0.45 * grow_t);
                if target_r > ball.radius {
                    let dr = target_r - ball.radius;
                    ball.radius = target_r;
                    ball.pos.y += dr;
                    // `max`: a Mega Slam or Snowball Effect may already have made it heavier.
                    ball.mass = ball.mass.max(ball.base_mass * (1.0 + 1.25 * grow_t));
                }
            }

            // Localized Surface Conditions (Black Ice & Deep Snow) + Skid -> Hook -> Roll Coulomb friction!
            let active_zone = if over_yonder {
                None
            } else {
                surface_zones
                    .iter()
                    .find(|sz| sz.contains(local_x, ball.pos.z))
                    .map(|sz| sz.kind)
            };

            let (mu, hook_scale, roll_drag) = match active_zone {
                Some(SurfaceZoneKind::BlackIce) => (0.006, 0.14, 0.012),
                Some(SurfaceZoneKind::DeepSnow) => (0.44, 0.65, 0.72),
                None => {
                    if over_yonder {
                        (0.38, 1.0, 0.52)
                    } else if ball.pos.z > oil.oil_end_z {
                        (oil.oil_mu, 1.0, 0.04)
                    } else {
                        (oil.dry_mu, oil.hook_strength, 0.04)
                    }
                }
            };

            let r_contact = -surf_normal * ball.radius;
            let v_contact = ball.vel + ball.ang_vel.cross(r_contact);
            let v_slip = v_contact - surf_normal * v_contact.dot(surf_normal);
            let slip_speed = v_slip.length();

            if slip_speed > 1e-4 {
                let slip_dir = v_slip / slip_speed;
                let max_friction_dv = mu * GRAVITY * dt;
                let full_stop_dv = slip_speed / 3.5;
                let dv = max_friction_dv.min(full_stop_dv);

                let accel = -slip_dir * dv;
                ball.vel.x += accel.x * hook_scale;
                ball.vel.z += accel.z;

                let delta_omega = r_contact.cross(accel * ball.mass) * ball.inv_inertia();
                ball.ang_vel += delta_omega;
            }

            ball.vel.x *= (1.0 - roll_drag * dt).max(0.0);
            ball.vel.z *= (1.0 - roll_drag * dt).max(0.0);
            ball.ang_vel.y *= (1.0 - 0.55 * dt).max(0.0);
        } else {
            ball.grounded = false;
            // Off the side of a sky-track where the edge check above does not look (behind the
            // foul line, or after bouncing off an elf): once it is under the deck it has fallen
            // out, and lands in the valley instead of dropping for ever.
            if !supported && ball.pos.y < surf_y {
                ball.fell_out = true;
                event = Some(SimEvent::FallOut { pos: ball.pos });
            }
        }
    }

    let ang_speed = ball.ang_vel.length();
    if ang_speed > 1e-5 {
        let axis = ball.ang_vel / ang_speed;
        let dq = Quat::from_axis_angle(axis, ang_speed.min(60.0) * dt);
        ball.rot = (dq * ball.rot).normalize();
    }

    event
}

/// One ball against every lane hazard (bumpers, gates, boost & spring pads) at hazard time `clock`.
/// Shared by the live roll and the aim preview so the preview can never disagree with the roll.
/// `used` remembers which one-shot pads this ball has already triggered.
fn collide_ball_with_hazards(
    ball: &mut Ball,
    hazards: &[LaneHazard],
    layout: &LaneLayout,
    moguls: &[MogulBump],
    clock: f32,
    used: &mut [bool],
    events: &mut Vec<SimEvent>,
) {
    for (h_idx, h) in hazards.iter().enumerate() {
        let (hx, hz) = h.world_pos_xz(layout, clock);
        let surf_y = layout.sample_surface_at(hx, hz, moguls, clock).0;
        match h.kind {
            HazardKind::TurboBoost => {
                if used.get(h_idx).copied().unwrap_or(false) {
                    continue;
                }
                if (ball.pos.x - hx).abs() < h.radius + ball.radius * 0.45
                    && (ball.pos.z - hz).abs() < h.half_len_z
                    && ball.grounded
                {
                    if let Some(u) = used.get_mut(h_idx) {
                        *u = true;
                    }
                    let horiz = Vec3::new(ball.vel.x, 0.0, ball.vel.z);
                    let dir = if horiz.length_squared() > 0.01 {
                        horiz.normalize()
                    } else {
                        Vec3::NEG_Z
                    };
                    ball.vel += dir * 3.6;
                    events.push(SimEvent::BoostPad {
                        pos: Vec3::new(hx, ball.pos.y, hz),
                    });
                }
            }
            HazardKind::SpringPad => {
                if used.get(h_idx).copied().unwrap_or(false) {
                    continue;
                }
                let dx = ball.pos.x - hx;
                let dz = ball.pos.z - hz;
                let hit_r = h.radius + ball.radius * 0.45;
                if dx * dx + dz * dz < hit_r * hit_r && ball.grounded {
                    if let Some(u) = used.get_mut(h_idx) {
                        *u = true;
                    }
                    ball.vel.y = ball.vel.y.max(3.65);
                    ball.vel.z -= 1.25;
                    ball.grounded = false;
                    events.push(SimEvent::SpringPadBounce {
                        pos: Vec3::new(hx, ball.pos.y, hz),
                    });
                }
            }
            HazardKind::PeppermintBumper | HazardKind::CrystalBumper => {
                let rest = if ball.kind == BallKind::StarPinball { 1.04 } else { 0.92 };
                let min_pop = if ball.kind == BallKind::StarPinball { 5.8 } else { 4.8 };
                if let Some(strength) =
                    collide_ball_with_bumper_2d(ball, hx, hz, surf_y, h.radius, 0.0, 0.0, rest, min_pop)
                {
                    events.push(SimEvent::BumperHit {
                        intensity: (strength / 12.0).clamp(0.25, 1.0),
                        pos: Vec3::new(hx, ball.pos.y + 0.08, hz),
                    });
                }
            }
            HazardKind::OrbitBumper => {
                let (hvx, hvz) = h.world_vel_xz(clock);
                let rest = if ball.kind == BallKind::StarPinball { 1.05 } else { 0.92 };
                if let Some(strength) = collide_ball_with_bumper_2d(ball, hx, hz, surf_y, h.radius, hvx, hvz, rest, 5.0)
                {
                    events.push(SimEvent::BumperHit {
                        intensity: (strength / 12.0).clamp(0.28, 1.0),
                        pos: Vec3::new(hx, ball.pos.y + 0.08, hz),
                    });
                }
            }
            HazardKind::MovingGift => {
                let (hvx, _) = h.world_vel_xz(clock);
                if let Some(strength) = collide_ball_with_bumper_2d(ball, hx, hz, surf_y, h.radius, hvx, 0.0, 0.80, 3.8)
                {
                    events.push(SimEvent::BumperHit {
                        intensity: (strength / 12.0).clamp(0.25, 1.0),
                        pos: Vec3::new(hx, ball.pos.y + 0.08, hz),
                    });
                }
            }
            HazardKind::SlidingGate => {
                let (hvx, _) = h.world_vel_xz(clock);
                if let Some(strength) =
                    collide_ball_with_gate_box(ball, hx, hz, surf_y, h.radius, h.half_len_z, hvx, 0.85, 4.2)
                {
                    events.push(SimEvent::BumperHit {
                        intensity: (strength / 11.0).clamp(0.32, 1.0),
                        pos: Vec3::new(ball.pos.x, ball.pos.y + 0.10, hz),
                    });
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collide_ball_with_bumper_2d(
    ball: &mut Ball,
    hx: f32,
    hz: f32,
    surf_y: f32,
    h_radius: f32,
    hvx: f32,
    hvz: f32,
    restitution: f32,
    min_bounce_speed: f32,
) -> Option<f32> {
    if ball.pos.y > surf_y + 0.62 {
        return None;
    }
    let dx = ball.pos.x - hx;
    let dz = ball.pos.z - hz;
    let min_dist = ball.radius + h_radius;
    let dist_sq = dx * dx + dz * dz;
    if dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
        return None;
    }
    let dist = dist_sq.sqrt();
    let nx = dx / dist;
    let nz = dz / dist;
    let pen = min_dist - dist;
    ball.pos.x += nx * (pen + 0.004);
    ball.pos.z += nz * (pen + 0.004);

    let rel_vx = ball.vel.x - hvx;
    let rel_vz = ball.vel.z - hvz;
    let vn = rel_vx * nx + rel_vz * nz;
    if vn >= 0.0 {
        return None;
    }
    let impulse = (-(1.0 + restitution) * vn).max(min_bounce_speed);
    ball.vel.x += nx * impulse;
    ball.vel.z += nz * impulse;
    Some(-vn)
}

#[allow(clippy::too_many_arguments)]
fn collide_ball_with_gate_box(
    ball: &mut Ball,
    hx: f32,
    hz: f32,
    surf_y: f32,
    half_x: f32,
    half_z: f32,
    hvx: f32,
    restitution: f32,
    min_bounce_speed: f32,
) -> Option<f32> {
    if ball.pos.y > surf_y + 0.58 {
        return None;
    }
    let closest_x = ball.pos.x.clamp(hx - half_x, hx + half_x);
    let closest_z = ball.pos.z.clamp(hz - half_z, hz + half_z);
    let dx = ball.pos.x - closest_x;
    let dz = ball.pos.z - closest_z;
    let dist_sq = dx * dx + dz * dz;
    if dist_sq >= ball.radius * ball.radius {
        return None;
    }
    let (nx, nz, pen) = if dist_sq > 1e-8 {
        let d = dist_sq.sqrt();
        (dx / d, dz / d, ball.radius - d)
    } else {
        // Ball center inside box — push out toward approach (+Z)
        (0.0, 1.0, ball.radius + half_z)
    };
    ball.pos.x += nx * (pen + 0.005);
    ball.pos.z += nz * (pen + 0.005);

    let rel_vx = ball.vel.x - hvx;
    let rel_vz = ball.vel.z;
    let vn = rel_vx * nx + rel_vz * nz;
    if vn >= 0.0 {
        return None;
    }
    let impulse = (-(1.0 + restitution) * vn).max(min_bounce_speed);
    ball.vel.x += nx * impulse;
    ball.vel.z += nz * impulse;
    Some(-vn)
}

fn closest_point_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < 1e-8 {
        return a;
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    a + ab * t
}

fn closest_points_between_segments(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);

    let (s, t) = if a <= 1e-6 && e <= 1e-6 {
        (0.0, 0.0)
    } else if a <= 1e-6 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-6 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom != 0.0 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    (p1 + d1 * s, p2 + d2 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perks::PerkId;
    use crate::stages::OVERKILL_MAX_LEVEL;

    fn run_to_settle(sim: &mut Bowling2Sim, trigger_at_z: Option<f32>) -> Vec<SimEvent> {
        let mut all_events = Vec::new();
        let mut triggered = false;
        for _ in 0..1200 {
            if !triggered
                && let Some(tz) = trigger_at_z
                && let Some(b) = sim.primary_ball()
                && b.pos.z <= tz
            {
                sim.trigger_power();
                triggered = true;
            }
            sim.step(1.0 / 120.0);
            all_events.extend(sim.drain_events());
            if sim.phase == Phase::Result {
                break;
            }
        }
        all_events
    }

    #[test]
    fn triple_split_spawns_three_live_balls_and_mega_split_spawns_five() {
        let mut sim = Bowling2Sim::new(42);
        sim.set_selected_ball(BallKind::TripleSplit);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.85,
            aim_angle: 0.0,
            spin: 0.0,
        });
        for _ in 0..45 {
            sim.step(1.0 / 120.0);
        }
        assert!(sim.trigger_power());
        assert_eq!(sim.balls.len(), 3);
        let _ = run_to_settle(&mut sim, None);
        assert!(sim.knocked_this_roll() >= 3);

        // With MegaSplit perk -> 5 balls!
        let mut perks = PerkLoadout::new();
        perks.add(PerkId::MegaSplit);
        sim.load_stage(StageId::WorkshopKickoff, perks);
        sim.set_selected_ball(BallKind::TripleSplit);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.85,
            aim_angle: 0.0,
            spin: 0.0,
        });
        for _ in 0..45 {
            sim.step(1.0 / 120.0);
        }
        assert!(sim.trigger_power());
        assert_eq!(sim.balls.len(), 5);
    }

    #[test]
    fn avalanche_ball_physically_grows_down_the_lane() {
        let mut sim = Bowling2Sim::new(77);
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        sim.set_selected_ball(BallKind::Avalanche);
        let initial_r = sim.balls[0].radius;
        let initial_m = sim.balls[0].mass;

        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.88,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let _ = run_to_settle(&mut sim, None);
        assert!(
            sim.balls[0].radius > initial_r * 1.25,
            "Avalanche ball should grow noticeably down the lane"
        );
        assert!(
            sim.balls[0].mass > initial_m * 1.60,
            "Avalanche mass should grow as it rolls"
        );
    }

    #[test]
    fn cracker_bomb_requires_manual_5th_tap_and_does_not_auto_detonate() {
        let mut sim = Bowling2Sim::new(101);
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        sim.set_selected_ball(BallKind::CrackerBomb);
        // Aim slightly right of the moving gift or wait for it to slide clear
        for _ in 0..60 {
            sim.step(1.0 / 60.0);
        }
        sim.launch(ThrowCommand {
            start_x: -0.20,
            power: 0.85,
            aim_angle: 0.02,
            spin: 0.0,
        });
        // No 5th tap -> should NOT auto-detonate!
        let events_no_tap = run_to_settle(&mut sim, None);
        assert!(
            !events_no_tap.iter().any(|e| matches!(e, SimEvent::BombExploded { .. })),
            "CrackerBomb must require timed 5th tap instead of auto-detonating"
        );

        // Now with timed 5th tap at the pocket -> explodes!
        sim.reset_rack();
        sim.elapsed = 0.2;
        sim.launch(ThrowCommand {
            start_x: -0.30,
            power: 0.85,
            aim_angle: 0.02,
            spin: 0.0,
        });
        let events_tapped = run_to_settle(&mut sim, Some(-11.8));
        assert!(
            events_tapped.iter().any(|e| matches!(e, SimEvent::BombExploded { .. })),
            "Timed 5th tap on CrackerBomb should detonate"
        );
        assert!(sim.knocked_this_roll() >= 4);
    }

    #[test]
    fn star_pinball_has_one_edge_save_shield_and_then_can_gutter() {
        let mut sim = Bowling2Sim::new(13);
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        sim.set_selected_ball(BallKind::StarPinball);
        assert_eq!(sim.balls[0].edge_saves_left, 1);

        // Aim sharply into the right wall -> first hit uses EdgeSave!
        sim.launch(ThrowCommand {
            start_x: 0.50,
            power: 0.90,
            aim_angle: 0.28,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, None);
        assert!(
            events.iter().any(|e| matches!(e, SimEvent::EdgeSave { .. })),
            "Star Pinball should trigger its 1 built-in EdgeSave"
        );
        assert_eq!(sim.balls[0].edge_saves_left, 0);
    }

    #[test]
    fn frosty_twin_split_center_void_causes_fall_out_on_lazy_center_throw() {
        let mut sim = Bowling2Sim::new(21);
        sim.load_stage(StageId::FrostyTwinSplit, PerkLoadout::new());
        sim.set_selected_ball(BallKind::TripleSplit);
        // Lazy dead-center throw drops right into the center void!
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.80,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, None);
        assert!(
            events.iter().any(|e| matches!(e, SimEvent::FallOut { .. })),
            "Straight center throw on Frosty Twin-Split should fall into the center chasm!"
        );
        assert!(sim.balls[0].fell_out);
        assert_eq!(sim.knocked_this_roll(), 0);
    }

    #[test]
    fn candy_launch_carnival_chasm_swallows_weak_or_center_throws_and_rewards_ramp_jump() {
        let mut sim = Bowling2Sim::new(33);
        sim.load_stage(StageId::CandyLaunchCarnival, PerkLoadout::new());
        sim.set_selected_ball(BallKind::TripleSplit);

        // Wait until the sliding gate slides to the side so the center gap is open -> falls into chasm!
        sim.elapsed = 0.85;
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.85,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let events_center = run_to_settle(&mut sim, None);
        assert!(
            events_center.iter().any(|e| matches!(e, SimEvent::FallOut { .. })),
            "Missing the twin ramps on Candy Launch Carnival should fall into the chasm!"
        );

        // Aim onto the left ramp while gate is on the right -> launches airborne across chasm!
        sim.reset_rack();
        sim.elapsed = 0.82; // gate shifted right (+x), left ramp wide open
        sim.launch(ThrowCommand {
            start_x: -0.52,
            power: 0.82,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let events_ramp = run_to_settle(&mut sim, Some(-6.6));
        assert!(
            events_ramp.iter().any(|e| matches!(e, SimEvent::RampLaunch { .. })),
            "Hitting a side ramp cleanly should trigger RampLaunch"
        );
        let stats = sim.compute_roll_style_stats();
        assert!(
            stats.mid_air_power,
            "Triggering split while vaulting the chasm should award Mid-Air Power!"
        );
    }

    #[test]
    fn kingpin_starts_with_two_armor_and_resists_single_weak_blast() {
        let mut sim = Bowling2Sim::new(2026);
        sim.load_stage(StageId::KingpinCitadel, PerkLoadout::new());
        let kp = sim
            .elves
            .iter()
            .find(|e| e.kind == ElfKind::Kingpin)
            .expect("stage 6 has Kingpin");
        assert_eq!(kp.armor, 2, "Kingpin boss should now start with Armor x2");

        // A single un-upgraded CrackerBomb blast right beside him cracks armor from 2->1 rather than instant-killing him
        let kp_pos = kp.com;
        sim.apply_radial_blast(kp_pos + Vec3::new(0.45, 0.0, 0.45), 1.80, 11.6, false);
        let kp_after = sim.elves.iter().find(|e| e.kind == ElfKind::Kingpin).unwrap();
        assert_eq!(kp_after.armor, 1, "First blast should crack mantle (2 -> 1)");
    }

    #[test]
    fn dodger_elves_actively_move_on_gingerbread_pinball() {
        let mut sim = Bowling2Sim::new(5);
        sim.load_stage(StageId::GingerbreadPinball, PerkLoadout::new());
        let dodger_idx = sim
            .elves
            .iter()
            .position(|e| e.kind == ElfKind::Dodger)
            .expect("stage 2 has dodgers");
        let x0 = sim.elves[dodger_idx].com.x;
        for _ in 0..60 {
            sim.step(1.0 / 60.0);
        }
        let x1 = sim.elves[dodger_idx].com.x;
        assert!((x1 - x0).abs() > 0.05, "Dodger elf should scurry laterally over time");
    }

    #[test]
    fn edge_bumper_shield_perk_grants_extra_edge_save() {
        let mut perks = PerkLoadout::new();
        perks.add(PerkId::CandyRails);
        let mut sim = Bowling2Sim::new(55);
        sim.load_stage(StageId::WorkshopKickoff, perks);
        sim.set_selected_ball(BallKind::TripleSplit);
        assert_eq!(sim.balls[0].edge_saves_left, 1);
        sim.launch(ThrowCommand {
            start_x: 0.52,
            power: 0.88,
            aim_angle: 0.25,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, None);
        assert!(events.iter().any(|e| matches!(e, SimEvent::EdgeSave { .. })));
    }

    fn straight_throw() -> ThrowCommand {
        ThrowCommand {
            start_x: 0.0,
            power: 0.9,
            aim_angle: 0.0,
            spin: 0.0,
        }
    }

    /// A fresh sim on `stage` with `ball` selected and already rolling down the middle.
    fn rolling(stage: StageId, perks: PerkLoadout, ball: BallKind) -> Bowling2Sim {
        let mut sim = Bowling2Sim::new(77);
        sim.load_stage(stage, perks);
        sim.set_selected_ball(ball);
        sim.launch(straight_throw());
        sim
    }

    fn perks_of(list: &[PerkId]) -> PerkLoadout {
        let mut perks = PerkLoadout::uncapped();
        for &p in list {
            perks.add(p);
        }
        perks
    }

    #[test]
    fn black_hole_opens_a_well_that_drags_the_rack_in_and_then_collapses() {
        let mut sim = rolling(StageId::WorkshopKickoff, PerkLoadout::new(), BallKind::BlackHole);
        let trigger_z = sim.layout.head_pin_z - 0.3;
        let events = run_to_settle(&mut sim, Some(trigger_z));
        let opened = events
            .iter()
            .position(|e| matches!(e, SimEvent::GravityWellOpened { .. }));
        let collapsed = events
            .iter()
            .position(|e| matches!(e, SimEvent::GravityWellCollapsed { .. }));
        assert!(opened.is_some() && collapsed > opened, "well must open, then collapse");
        assert!(sim.wells.is_empty());
        assert!(sim.knocked_count() >= 7, "only {} of 10 went down", sim.knocked_count());
    }

    #[test]
    fn jumbo_jingle_more_than_doubles_in_size_on_the_fifth_tap() {
        let mut sim = rolling(StageId::WorkshopKickoff, PerkLoadout::new(), BallKind::JumboJingle);
        for _ in 0..40 {
            sim.step(1.0 / 120.0);
        }
        let (radius, mass) = (sim.balls[0].radius, sim.balls[0].mass);
        assert!(sim.trigger_power());
        assert!(sim.balls[0].radius > radius * 2.0 && sim.balls[0].mass > mass * 2.0);
        assert!(sim.balls[0].radius <= MAX_BALL_RADIUS);
        assert!(!sim.trigger_power(), "one charge without Second Wind");
    }

    #[test]
    fn second_wind_grants_a_second_power_charge_every_roll() {
        let mut sim = rolling(
            StageId::WorkshopKickoff,
            perks_of(&[PerkId::SecondWind]),
            BallKind::StarPinball,
        );
        for _ in 0..30 {
            sim.step(1.0 / 120.0);
        }
        assert!(sim.trigger_power() && sim.trigger_power());
        assert!(!sim.trigger_power());
        let _ = run_to_settle(&mut sim, None);
        sim.prepare_next_roll(true);
        sim.launch(straight_throw());
        assert_eq!(sim.powers_left, 2, "charges refill for the next roll");
    }

    #[test]
    fn snowball_popcorn_and_parting_gift_perks_all_fire_on_a_big_rack() {
        let stage = StageId::Overkill(3);
        let mut sim = rolling(
            stage,
            perks_of(&[PerkId::SnowballEffect, PerkId::PopcornRack, PerkId::PartingGift]),
            BallKind::TripleSplit,
        );
        let thrown_radius = sim.balls[0].radius;
        let events = run_to_settle(&mut sim, None);
        assert!(
            sim.balls[0].radius > thrown_radius * 1.1,
            "Snowball Effect must grow the ball"
        );
        assert!(events.iter().any(|e| matches!(e, SimEvent::PopcornPop { .. })));
        assert!(events.iter().any(|e| matches!(e, SimEvent::PartingGift { .. })));

        let mut plain = rolling(stage, PerkLoadout::uncapped(), BallKind::TripleSplit);
        let events = run_to_settle(&mut plain, None);
        assert_eq!(plain.balls[0].radius, thrown_radius);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, SimEvent::PopcornPop { .. } | SimEvent::PartingGift { .. }))
        );
    }

    #[test]
    fn colossus_cannot_be_bowled_over_until_his_armor_is_blasted_off() {
        let mut sim = Bowling2Sim::new(5);
        sim.load_stage(StageId::ColossusColiseum, PerkLoadout::new());
        let idx = sim.elves.iter().position(|e| e.kind == ElfKind::Colossus).unwrap();
        assert_eq!((sim.elves[idx].armor, sim.elves[idx].mass()), (5, 30.0));
        assert!(sim.boss_standing());

        let settle = |sim: &mut Bowling2Sim| {
            for _ in 0..240 {
                sim.step_elves(1.0 / 240.0);
                sim.resolve_elf_elf_collisions(false);
                sim.resolve_elf_floor_and_walls(1.0 / 240.0);
                sim.update_knocked_flags();
            }
        };
        let side = Vec3::new(0.5, 0.2, 0.3);
        for hit in 1..=4 {
            let at = sim.elves[idx].com + side;
            sim.apply_radial_blast(at, 2.0, 11.0, false);
            settle(&mut sim);
            assert_eq!(sim.elves[idx].armor, 5 - hit);
            assert!(!sim.elves[idx].knocked, "still armored after blast {hit}");
        }
        // The same shoulder barge that an armored Colossus ignores...
        let barge = |sim: &mut Bowling2Sim| {
            let at = sim.elves[idx].com + Vec3::new(0.0, 0.9, 0.0);
            sim.elves[idx].hit = true;
            sim.elves[idx].apply_impulse(Vec3::new(0.0, 0.0, -42.0), at);
        };
        barge(&mut sim);
        settle(&mut sim);
        assert!(!sim.elves[idx].knocked && sim.boss_standing());

        // ...bowls him over once the last plate is gone and he is hollow chocolate.
        let at = sim.elves[idx].com + side;
        sim.apply_radial_blast(at, 2.0, 11.0, false);
        settle(&mut sim);
        assert_eq!(sim.elves[idx].armor, 0);
        assert!(sim.elves[idx].mass() < 10.0);
        barge(&mut sim);
        settle(&mut sim);
        assert!(sim.elves[idx].knocked && !sim.boss_standing());
    }

    #[test]
    fn overkill_racks_fit_on_their_decks_without_overlapping() {
        for level in 1..=OVERKILL_MAX_LEVEL {
            let mut sim = Bowling2Sim::new(1);
            sim.load_stage(StageId::Overkill(level), PerkLoadout::uncapped());
            let layout = &sim.layout;
            for (i, a) in sim.elves.iter().enumerate() {
                let local_x = a.com.x - layout.center_x(a.com.z);
                assert!(
                    local_x.abs() + a.radius() <= layout.half_width_at(a.com.z),
                    "level {level}: elf {i} hangs over the side"
                );
                assert!(
                    a.com.z - a.radius() > layout.deck_end_z,
                    "level {level}: elf {i} off the back"
                );
                for b in &sim.elves[i + 1..] {
                    let gap = Vec3::new(a.com.x - b.com.x, 0.0, a.com.z - b.com.z).length();
                    assert!(gap > a.radius() + b.radius(), "level {level}: elves overlap ({gap})");
                }
            }
        }
    }

    /// A brushed elf rights itself, on a ten-elf rack as much as in a crowd. (The small racks used
    /// to fall over at any touch: their righting torque was weaker than gravity at every lean.)
    #[test]
    fn a_nudge_topples_nobody_on_any_size_of_rack() {
        // The small racks shrug off a shove with some lean in it too; a crowd is packed tighter.
        for (stage, lean) in [
            (StageId::WorkshopKickoff, -0.6),
            (StageId::AvalancheAlpine, -0.6),
            (StageId::Overkill(4), 0.0),
        ] {
            let mut sim = Bowling2Sim::new(9);
            sim.load_stage(stage, PerkLoadout::uncapped());
            sim.elves[0].hit = true;
            sim.elves[0].vel = Vec3::new(0.0, 0.0, -0.3);
            sim.elves[0].ang_vel = Vec3::new(lean, 0.0, 0.0);
            for _ in 0..1200 {
                sim.step_elves(1.0 / 240.0);
                sim.resolve_elf_elf_collisions(false);
                sim.resolve_elf_floor_and_walls(1.0 / 240.0);
                sim.update_knocked_flags();
            }
            assert_eq!(sim.knocked_count(), 0, "{stage:?}");
            assert!((sim.elves[0].rot * Vec3::Y).y > 0.99, "{stage:?}: back on its feet");
        }
    }

    #[test]
    fn a_replayed_boss_keeps_the_cracks_in_his_armor() {
        let mut sim = Bowling2Sim::new(5);
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        assert_eq!(sim.boss_armor(), None);

        sim.load_stage(StageId::ColossusColiseum, PerkLoadout::new());
        assert_eq!(sim.boss_armor(), Some(5));
        let idx = sim.elves.iter().position(|e| e.kind == ElfKind::Colossus).unwrap();
        let at = sim.elves[idx].com + Vec3::new(0.5, 0.2, 0.3);
        sim.apply_radial_blast(at, 2.0, 11.0, false);
        sim.apply_radial_blast(at, 2.0, 11.0, false);
        let left = sim.boss_armor();
        assert_eq!(left, Some(3));

        // The rematch: a fresh rack, the same dented boss, and his Kingpin lieutenants untouched.
        sim.load_stage(StageId::ColossusColiseum, PerkLoadout::new());
        sim.carry_boss_armor(left.unwrap());
        assert_eq!(sim.boss_armor(), Some(3));
        assert!(
            sim.elves
                .iter()
                .filter(|e| e.kind == ElfKind::Kingpin)
                .all(|e| e.armor == 2)
        );
        // Armor is never handed back.
        sim.carry_boss_armor(5);
        assert_eq!(sim.boss_armor(), Some(3));
    }

    /// Snowball Effect can have an Avalanche past the Mega Slam's own size ceiling: the slam used
    /// to shrink it back down to that.
    #[test]
    fn mega_slam_never_shrinks_a_snowballed_avalanche() {
        let mut perks = PerkLoadout::uncapped();
        for _ in 0..6 {
            perks.add(PerkId::SnowballEffect);
        }
        let mut sim = Bowling2Sim::new(3);
        sim.load_stage(StageId::Overkill(3), perks);
        sim.set_selected_ball(BallKind::Avalanche);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.9,
            aim_angle: 0.0,
            spin: 0.0,
        });
        for _ in 0..1200 {
            sim.step(1.0 / 120.0);
            if sim.balls[0].hit_elf_count >= 6 {
                break;
            }
        }
        let (radius, mass) = (sim.balls[0].radius, sim.balls[0].mass);
        assert!(
            radius > sim.balls[0].base_radius * 1.55,
            "the snowball has outgrown the slam cap"
        );
        assert!(sim.trigger_power());
        assert!(sim.balls[0].radius >= radius && sim.balls[0].mass > mass);
    }

    #[test]
    fn breaking_the_lane_drops_everything_and_stays_finite_under_absurd_perk_stacks() {
        let mut perks = PerkLoadout::uncapped();
        for &perk in &PerkId::ALL {
            for _ in 0..6 {
                perks.add(perk);
            }
        }
        let mut sim = rolling(StageId::Overkill(OVERKILL_MAX_LEVEL), perks, BallKind::BlackHole);
        let trigger_z = sim.layout.head_pin_z - 1.0;
        let mut events = run_to_settle(&mut sim, Some(trigger_z));
        sim.break_lane();
        sim.break_lane();
        for _ in 0..600 {
            sim.step(1.0 / 120.0);
        }
        events.extend(sim.drain_events());
        assert_eq!(events.iter().filter(|e| matches!(e, SimEvent::LaneBroken)).count(), 1);
        assert!(sim.lane_broken && sim.break_clock > 4.0);
        let deck_y = sim.layout.deck_y();
        for elf in sim.elves.iter().filter(|e| !e.removed) {
            assert!(elf.knocked && elf.com.is_finite() && elf.vel.is_finite() && elf.rot.is_finite());
            assert!(elf.vel.length() <= MAX_ELF_SPEED * 1.01);
            let airborne = elf.vel.length() > 1.0;
            assert!(
                elf.com.y < deck_y || airborne,
                "an elf is still standing on the broken deck"
            );
        }
        for ball in &sim.balls {
            assert!(ball.pos.is_finite() && ball.vel.is_finite() && ball.radius <= MAX_BALL_RADIUS);
        }
    }

    /// Where the autopilot (and these tests) fire each ball's 5th-tap power.
    fn power_trigger_z(ball: BallKind, layout: &LaneLayout) -> f32 {
        let head_z = layout.head_pin_z;
        match ball {
            BallKind::CrackerBomb => head_z - 0.1,
            BallKind::Avalanche => head_z + 0.3,
            BallKind::TripleSplit => head_z + 3.2,
            BallKind::StarPinball => head_z + 2.8,
            BallKind::BlackHole => head_z - layout.deck_depth() * 0.30,
            BallKind::JumboJingle => head_z + 1.6,
        }
    }

    /// Best and average first-roll knockdown over a grid of lines and three balls, per stage.
    fn survey_stage(stage: StageId, perks: &PerkLoadout) -> (usize, usize, f32) {
        let layout = stage.layout();
        let (mut best, mut total_elves, mut sum, mut samples) = (0usize, 0usize, 0usize, 0usize);
        for &ball in &[stage.recommended_ball(), BallKind::Avalanche, BallKind::CrackerBomb] {
            for &sx in &[-0.54_f32, -0.25, 0.0, 0.25, 0.54] {
                for &ang in &[-0.14_f32, -0.06, 0.0, 0.06, 0.14] {
                    for &spin in &[-0.75_f32, 0.0, 0.75] {
                        for &t0 in &[0.0_f32, 0.85] {
                            let mut sim = Bowling2Sim::new(1234);
                            sim.load_stage(stage, perks.clone());
                            sim.set_selected_ball(ball);
                            sim.elapsed = t0;
                            total_elves = sim.elves.len();
                            sim.launch(ThrowCommand {
                                start_x: sx,
                                power: 0.90,
                                aim_angle: ang,
                                spin,
                            });
                            let _ = run_to_settle(&mut sim, Some(power_trigger_z(ball, &layout)));
                            let k = sim.knocked_this_roll();
                            best = best.max(k);
                            sum += k;
                            samples += 1;
                        }
                    }
                }
            }
        }
        (best, total_elves, sum as f32 / samples as f32)
    }

    #[test]
    fn every_stage_is_beatable_with_skillful_lines() {
        let results: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = StageId::ALL
                .into_iter()
                .map(|stage| scope.spawn(move || (stage, survey_stage(stage, &PerkLoadout::new()))))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for (stage, (best, total, avg)) in results {
            eprintln!("Stage {stage:?}: best={best}/{total} | avg={avg:.1}/{total}");
            assert!(
                best >= total / 2,
                "Stage {stage:?} must have skillful lines knocking at least half the rack in 1 vanilla roll (got {best}/{total})"
            );
        }
    }

    /// A whole round played by a patient expert: before every roll they try a grid of lines with
    /// several balls and keep the best one. Returns `(knocked, rack size, boss still standing)`.
    fn greedy_round(stage: StageId, perks: &PerkLoadout, rolls: usize) -> (usize, usize, bool) {
        let layout = stage.layout();
        let mut sim = Bowling2Sim::new(4321);
        sim.load_stage(stage, perks.clone());
        let total = sim.elves.len();
        let balls = [
            stage.recommended_ball(),
            BallKind::CrackerBomb,
            BallKind::BlackHole,
            BallKind::JumboJingle,
        ];
        for roll in 0..rolls {
            let mut best: Option<Bowling2Sim> = None;
            for &ball in &balls {
                for &sx in &[-0.5_f32, -0.25, 0.0, 0.25, 0.5] {
                    for &ang in &[-0.08_f32, 0.0, 0.08] {
                        for &wait in &[0usize, 50, 100, 150] {
                            let mut trial = sim.clone();
                            trial.set_selected_ball(ball);
                            for _ in 0..wait {
                                trial.step(1.0 / 120.0);
                            }
                            trial.launch(ThrowCommand {
                                start_x: sx,
                                power: 0.90,
                                aim_angle: ang,
                                spin: 0.0,
                            });
                            let _ = run_to_settle(&mut trial, Some(power_trigger_z(ball, &layout)));
                            if best.as_ref().is_none_or(|b| trial.knocked_count() > b.knocked_count()) {
                                best = Some(trial);
                            }
                        }
                    }
                }
            }
            sim = best.unwrap();
            if sim.standing_count() == 0 {
                break;
            }
            if roll + 1 < rolls {
                sim.prepare_next_roll(false);
            }
        }
        (sim.knocked_count(), total, sim.boss_standing())
    }

    /// First-roll knockdowns of every line in a grid that touches the rack at all, sorted.
    fn first_roll_spread(stage: StageId, perks: &PerkLoadout, ball: BallKind) -> Vec<usize> {
        let layout = stage.layout();
        let mut out = Vec::new();
        for &sx in &[-0.5_f32, -0.25, 0.0, 0.25, 0.5] {
            for &ang in &[-0.08_f32, 0.0, 0.08] {
                for &wait in &[0usize, 100] {
                    let mut sim = Bowling2Sim::new(4321);
                    sim.load_stage(stage, perks.clone());
                    sim.set_selected_ball(ball);
                    for _ in 0..wait {
                        sim.step(1.0 / 120.0);
                    }
                    sim.launch(ThrowCommand {
                        start_x: sx,
                        power: 0.90,
                        aim_angle: ang,
                        spin: 0.0,
                    });
                    let _ = run_to_settle(&mut sim, Some(power_trigger_z(ball, &layout)));
                    if sim.impacts > 0 {
                        out.push(sim.knocked_this_roll());
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Tuning survey, not a test: `cargo test -p elf-bowling-2 survey -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn survey_mega_stages_and_overkill_levels() {
        let draft = [
            PerkId::GiantBoulder,
            PerkId::BigBoom,
            PerkId::PopcornRack,
            PerkId::DominoFever,
            PerkId::MegaSplit,
            PerkId::SnowballEffect,
            PerkId::SecondWind,
            PerkId::PartingGift,
            PerkId::CrackerParty,
        ];
        let mut jobs: Vec<(String, StageId, PerkLoadout, usize)> = Vec::new();
        for (i, &stage) in StageId::ALL.iter().enumerate() {
            let mut perks = PerkLoadout::new();
            jobs.push((format!("{stage:?} vanilla"), stage, perks.clone(), 2));
            if i >= 5 {
                for &p in draft.iter().take(i) {
                    perks.add(p);
                }
                jobs.push((format!("{stage:?} +{i} perks"), stage, perks, 2));
            }
        }
        for level in 1..=OVERKILL_MAX_LEVEL {
            jobs.push((
                format!("Overkill {level} vanilla"),
                StageId::Overkill(level),
                PerkLoadout::uncapped(),
                3,
            ));
            let mut perks = PerkLoadout::uncapped();
            for k in 0..(level as usize - 1) {
                perks.add(draft[k % draft.len()]);
            }
            jobs.push((format!("Overkill {level} +perks"), StageId::Overkill(level), perks, 3));
        }
        let results: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = jobs
                .iter()
                .map(|(name, stage, perks, rolls)| {
                    scope.spawn(move || {
                        let spreads: Vec<String> = BallKind::ALL
                            .iter()
                            .map(|&ball| {
                                let s = first_roll_spread(*stage, perks, ball);
                                if s.is_empty() {
                                    "  -/  -".to_string()
                                } else {
                                    format!("{:3}/{:3}", s[s.len() / 2], s[s.len() - 1])
                                }
                            })
                            .collect();
                        (name, greedy_round(*stage, perks, *rolls), spreads.join(" "))
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        eprintln!(
            "{:34} greedy round          first roll median/best: Split Aval Bomb Pinb Hole Jumbo",
            ""
        );
        for (name, (knocked, total, boss_up), spreads) in results {
            eprintln!(
                "{name:34} {knocked:3}/{total:3} ({:3.0}%) boss_up={boss_up:5} | {spreads}",
                100.0 * knocked as f32 / total as f32
            );
        }
    }

    fn throw_grid() -> Vec<ThrowCommand> {
        let mut grid = Vec::new();
        for start_x in [-0.64_f32, -0.3, 0.0, 0.3, 0.64] {
            for aim_angle in [-0.27_f32, -0.12, 0.0, 0.12, 0.27] {
                for spin in [-1.0_f32, 0.0, 1.0] {
                    for power in [0.22_f32, 0.6, 1.0] {
                        grid.push(ThrowCommand {
                            start_x,
                            power,
                            aim_angle,
                            spin,
                        });
                    }
                }
            }
        }
        grid
    }

    fn xz_distance_to_path(p: Vec3, path: &[Vec3]) -> f32 {
        let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
        path.windows(2)
            .map(|w| closest_point_on_segment(flat(p), flat(w[0]), flat(w[1])).distance(flat(p)))
            .fold(f32::MAX, f32::min)
    }

    /// The aim guide's whole promise: launch now and the ball follows the line, through every
    /// bumper, gate, pad, gust and edge, until it reaches an elf (dodgers included) or is lost as drawn.
    #[test]
    fn aim_preview_matches_the_real_roll_on_every_stage() {
        let stages: Vec<StageId> = StageId::ALL.into_iter().chain([StageId::Overkill(3)]).collect();
        let tallies: Vec<(usize, usize)> = std::thread::scope(|scope| {
            let handles: Vec<_> = stages
                .iter()
                .map(|&stage| scope.spawn(move || preview_matches_roll_on(stage)))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let throws: usize = tallies.iter().map(|t| t.0).sum();
        let undecided: usize = tallies.iter().map(|t| t.1).sum();
        assert!(
            undecided * 100 < throws,
            "{undecided} of {throws} previews never resolved"
        );
    }

    fn preview_matches_roll_on(stage: StageId) -> (usize, usize) {
        let (mut throws, mut undecided) = (0, 0);
        {
            for &ball in &BallKind::ALL {
                for (i, cmd) in throw_grid().into_iter().enumerate() {
                    let mut sim = Bowling2Sim::new(7);
                    sim.load_stage(stage, PerkLoadout::new());
                    sim.set_selected_ball(ball);
                    // Aim for a different length of time per throw so moving hazards are caught everywhere.
                    for _ in 0..(i * 13 % 300) {
                        sim.step(1.0 / 120.0);
                    }
                    let preview = sim.preview_trajectory(cmd);
                    let what = format!("{stage:?} {ball:?} {cmd:?} -> {:?}", preview.end);
                    assert!(preview.points.iter().all(|p| p.is_finite()), "{what}");

                    sim.launch(cmd);
                    let mut path = vec![sim.balls[0].pos];
                    for _ in 0..(preview.duration * 120.0).round() as usize {
                        sim.step(1.0 / 120.0);
                        path.push(sim.balls[0].pos);
                    }

                    // The last point of an elf impact is the contact itself, which the roll then resolves.
                    let drawn = preview.points.len() - usize::from(preview.end == AimPreviewEnd::ElfImpact);
                    for p in &preview.points[..drawn] {
                        let off = xz_distance_to_path(*p, &path);
                        // Slack only for the corner a bounce cuts between two recorded roll positions
                        // (a boosted ball covers 0.16 a step); still under half a ball radius.
                        assert!(off < 0.085, "{what}: line is {off} away from the roll at {p}");
                    }

                    throws += 1;
                    let b = &sim.balls[0];
                    match preview.end {
                        AimPreviewEnd::Gutter => assert!(b.in_gutter && sim.impacts == 0, "{what}"),
                        AimPreviewEnd::FellOut => assert!(b.fell_out && sim.impacts == 0, "{what}"),
                        AimPreviewEnd::Missed => assert!(sim.impacts == 0 && !b.in_gutter, "{what}"),
                        AimPreviewEnd::ElfImpact => assert!(sim.impacts > 0, "{what}"),
                        // A feeble throw can still be pinballing about when the preview's time is up.
                        AimPreviewEnd::Undecided => undecided += 1,
                    }
                }
            }
        }
        (throws, undecided)
    }

    #[test]
    fn aim_preview_runs_the_whole_lane_and_reports_how_the_throw_ends() {
        let straight = |start_x: f32| ThrowCommand {
            start_x,
            power: 0.78,
            aim_angle: 0.0,
            spin: 0.0,
        };
        let mut sim = Bowling2Sim::new(7);

        // Workshop Kickoff: down the middle reaches the rack, so the line spans the lane.
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        let hit = (0..400)
            .find_map(|_| {
                sim.step(1.0 / 120.0); // wait for the sweeping gift to clear the centre line
                let preview = sim.preview_trajectory(straight(0.0));
                (preview.end == AimPreviewEnd::ElfImpact).then_some(preview)
            })
            .expect("a centre throw reaches the rack at some point in the gift's sweep");
        assert!(hit.points.last().unwrap().z < sim.layout.head_pin_z + 0.6);
        // Dashes are evenly spaced, whatever the ball's speed.
        for w in hit.points[..hit.points.len() - 1].windows(2) {
            let gap = Vec3::new(w[1].x - w[0].x, 0.0, w[1].z - w[0].z).length();
            assert!((0.38..0.46).contains(&gap), "dash gap {gap}");
        }

        // ...but a throw at the peppermint bumper guarding the waist is drawn bouncing off it.
        let bumped = sim.preview_trajectory(straight(0.45));
        assert!(!bumped.bounces.is_empty());
        assert!(bumped.end.is_miss());

        // Frosty Twin-Split: the lazy centre throw is drawn dropping into the void.
        sim.load_stage(StageId::FrostyTwinSplit, PerkLoadout::new());
        assert_eq!(sim.preview_trajectory(straight(0.0)).end, AimPreviewEnd::FellOut);

        // Kingpin's Citadel: the piston gate never leaves the centre line open.
        sim.load_stage(StageId::KingpinCitadel, PerkLoadout::new());
        for _ in 0..12 {
            for _ in 0..25 {
                sim.step(1.0 / 120.0);
            }
            let gated = sim.preview_trajectory(straight(0.0));
            assert!(!gated.bounces.is_empty() && gated.end.is_miss());
        }
    }

    /// Elves lying on their sides, whatever the scoreboard says.
    fn toppled(sim: &Bowling2Sim) -> usize {
        sim.elves
            .iter()
            .filter(|e| !e.removed && (e.rot * Vec3::Y).y < 0.48)
            .count()
    }

    /// Elfpocalypse Arena's gate can knock a soft throw back up the downhill catwalk; it rolls down
    /// again and reaches the rack later than a direct throw ever would. The roll must wait for it.
    #[test]
    fn a_ball_knocked_back_up_the_lane_is_waited_for_before_the_roll_is_scored() {
        let mut sim = Bowling2Sim::new(5);
        sim.load_stage(StageId::ElfpocalypseArena, PerkLoadout::new());
        sim.set_selected_ball(BallKind::BlackHole);
        sim.launch(ThrowCommand {
            start_x: 0.6,
            power: 0.5,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let mut events = Vec::new();
        for _ in 0..(20 * 120) {
            sim.step(1.0 / 120.0);
            events.extend(sim.drain_events());
            if sim.phase == Phase::Result {
                break;
            }
        }
        assert_eq!(sim.phase, Phase::Result);
        assert!(
            events.iter().any(|e| matches!(e, SimEvent::BumperHit { .. })),
            "this throw is meant to bounce off the gate"
        );
        let scored = sim.compute_roll_style_stats().knocked;

        // The ball was always going to reach the rack: it must have by the time the roll is scored.
        for _ in 0..(6 * 120) {
            sim.step(1.0 / 120.0);
        }
        let lying = toppled(&sim);
        assert!(
            scored > 0,
            "roll scored {scored} elves, then the ball arrived and floored {lying}"
        );
    }

    /// Once a roll is scored the scoreboard is closed: a cracker whose fuse is still burning must
    /// not take itself (uncredited) out of the rack afterwards.
    #[test]
    fn nothing_is_knocked_down_after_the_roll_is_scored() {
        for (stage, ball, power, start_x, aim_angle, spin) in [
            (StageId::Overkill(3), BallKind::CrackerBomb, 0.22, 0.0, 0.0, -1.0),
            (StageId::Overkill(2), BallKind::StarPinball, 0.5, -0.3, 0.1, -1.0),
            (StageId::Overkill(4), BallKind::Avalanche, 0.3, -0.3, 0.0, -1.0),
        ] {
            let mut sim = Bowling2Sim::new(5);
            sim.load_stage(stage, PerkLoadout::new());
            sim.set_selected_ball(ball);
            sim.launch(ThrowCommand {
                start_x,
                power,
                aim_angle,
                spin,
            });
            let _ = run_to_settle(&mut sim, None);
            assert_eq!(sim.phase, Phase::Result);
            let scored = sim.compute_roll_style_stats();
            let down = sim.knocked_count();
            for _ in 0..(4 * 120) {
                sim.step(1.0 / 120.0);
            }
            assert_eq!(
                sim.knocked_count(),
                down,
                "{stage:?} {ball:?}: {} elves were scored, then more went down unscored",
                scored.knocked
            );
        }
    }

    /// A gate can send a soft throw back up the lane and off the side of the sky-track behind the
    /// foul line. That is a fall-out like any other: the ball lands in the valley and the roll ends.
    #[test]
    fn a_ball_knocked_off_the_track_behind_the_foul_line_falls_out_and_lands() {
        let mut sim = Bowling2Sim::new(5);
        sim.load_stage(StageId::KingpinCitadel, PerkLoadout::new());
        sim.set_selected_ball(BallKind::TripleSplit);
        sim.launch(ThrowCommand {
            start_x: -0.6,
            power: 0.22,
            aim_angle: 0.2,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, None);
        assert_eq!(sim.phase, Phase::Result);
        let ball = &sim.balls[0];
        assert!(
            ball.pos.z > LANE_START_Z,
            "this throw is meant to come back past the foul line"
        );
        assert!(
            ball.pos.y >= sim.layout.yonder_floor_y(),
            "the ball is still falling, {} below the valley floor",
            sim.layout.yonder_floor_y() - ball.pos.y
        );
        assert!(ball.fell_out && events.iter().any(|e| matches!(e, SimEvent::FallOut { .. })));
        assert!(sim.compute_roll_style_stats().fell_out);
    }

    #[test]
    fn every_stage_and_ball_settles_without_nans() {
        let overkill = (1..=OVERKILL_MAX_LEVEL).map(StageId::Overkill);
        for stage in StageId::ALL.into_iter().chain(overkill) {
            for &ball in &BallKind::ALL {
                let mut sim = Bowling2Sim::new(9001);
                sim.load_stage(stage, PerkLoadout::new());
                sim.set_selected_ball(ball);
                let cmd = ThrowCommand {
                    start_x: 0.0,
                    power: 0.85,
                    aim_angle: 0.0,
                    spin: 0.0,
                };
                let preview = sim.preview_trajectory(cmd);
                assert!(preview.points.len() >= 2);
                assert!(preview.points.iter().all(|p| p.is_finite()));

                sim.launch(cmd);
                let _ = run_to_settle(&mut sim, Some(power_trigger_z(ball, &stage.layout())));
                assert_eq!(sim.phase, Phase::Result, "stage {stage:?} with {ball:?} did not settle");
                assert!(sim.balls.iter().all(|b| b.pos.is_finite() && b.vel.is_finite()));
                assert!(sim.elves.iter().all(|e| e.com.is_finite() && e.rot.is_finite()));
            }
        }
    }
}
