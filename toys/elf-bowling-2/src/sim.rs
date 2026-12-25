use engine::sim::Rng;
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::balls::BallKind;
use crate::perks::PerkLoadout;
use crate::rules::RollStyleStats;
use crate::stages::{HazardKind, LaneHazard, LaneLayout, LaneRamp, MogulBump, OilProfile, StageId};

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
pub const ELF_BASE_MASS: f32 = 1.55;

const GRAVITY: f32 = 9.81 * 1.18;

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
}

impl ElfKind {
    pub fn radius(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_RADIUS,
            ElfKind::Dodger => 0.128,
            ElfKind::Heavy => 0.165,
            ElfKind::Cracker => 0.136,
            ElfKind::Kingpin => 0.220,
        }
    }

    pub fn height(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_HEIGHT,
            ElfKind::Dodger => 0.66,
            ElfKind::Heavy => 0.78,
            ElfKind::Cracker => 0.70,
            ElfKind::Kingpin => 1.14,
        }
    }

    pub fn com_y(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_COM_Y,
            ElfKind::Dodger => 0.245,
            ElfKind::Heavy => 0.30,
            ElfKind::Cracker => 0.265,
            ElfKind::Kingpin => 0.44,
        }
    }

    pub fn mass(self) -> f32 {
        match self {
            ElfKind::Regular => ELF_BASE_MASS,
            ElfKind::Dodger => 1.45,
            ElfKind::Heavy => 3.85,
            ElfKind::Cracker => 1.50,
            ElfKind::Kingpin => 5.20,
        }
    }

    pub fn points(self) -> u32 {
        match self {
            ElfKind::Regular => 10,
            ElfKind::Dodger => 15,
            ElfKind::Heavy => 20,
            ElfKind::Cracker => 20,
            ElfKind::Kingpin => 100,
        }
    }

    pub fn visual_scale(self) -> f32 {
        match self {
            ElfKind::Regular => 1.0,
            ElfKind::Dodger => 0.96,
            ElfKind::Heavy => 1.18,
            ElfKind::Cracker => 1.03,
            ElfKind::Kingpin => 1.66,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    BallLanded { intensity: f32 },
    BallElfHit { intensity: f32, elf_id: usize, elf_kind: ElfKind },
    ElfElfHit { intensity: f32 },
    RailBank { intensity: f32, pos: Vec3 },
    BumperHit { intensity: f32, pos: Vec3 },
    BoostPad { pos: Vec3 },
    RampLaunch { pos: Vec3 },
    PowerTriggered { kind: BallKind, pos: Vec3, mid_air: bool },
    CrackerExploded { pos: Vec3, radius: f32 },
    BombExploded { pos: Vec3, radius: f32 },
    ShockwaveSlam { pos: Vec3, radius: f32 },
    KingpinCrownPop { pos: Vec3 },
    KingpinDown { pos: Vec3 },
    GutterEntered,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowCommand {
    pub start_x: f32,
    pub power: f32,
    pub aim_angle: f32,
    pub spin: f32,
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
    pub gutter_side: f32,
    pub launched: bool,
    pub grounded: bool,
    pub on_ramp_idx: Option<usize>,
    pub banked_off_rail: bool,
    pub exploded: bool,
    pub is_helper: bool,
    pub hit_elf_count: u32,
}

impl Ball {
    pub fn at_start(start_x: f32, kind: BallKind, perks: &PerkLoadout) -> Self {
        let radius = BALL_RADIUS * kind.base_radius_scale() * perks.ball_radius_scale();
        let mass = BALL_MASS * kind.base_mass_scale() * perks.ball_mass_scale();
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
            gutter_side: 0.0,
            launched: false,
            grounded: true,
            on_ramp_idx: None,
            banked_off_rail: false,
            exploded: false,
            is_helper: false,
            hit_elf_count: 0,
        }
    }

    pub fn inv_mass(&self) -> f32 {
        1.0 / self.mass.max(0.2)
    }

    pub fn inv_inertia(&self) -> f32 {
        let inertia = 0.4 * self.mass * self.radius * self.radius;
        1.0 / inertia.max(1e-4)
    }

    fn from_throw(cmd: ThrowCommand, kind: BallKind, perks: &PerkLoadout) -> Self {
        let mut ball = Self::at_start(cmd.start_x, kind, perks);
        let power = cmd.power.clamp(0.0, 1.0);
        let speed = (7.2 + power * 7.8) * kind.speed_mult() * perks.speed_scale();
        let angle = cmd.aim_angle.clamp(-0.36, 0.36);
        let fwd = Vec3::new(angle.sin(), 0.0, -angle.cos());
        let right = Vec3::new(angle.cos(), 0.0, angle.sin());

        ball.pos.y = ball.radius + 0.065 + power * 0.04;
        ball.vel = fwd * speed + Vec3::new(0.0, 0.42 + power * 0.22, 0.0);
        ball.grounded = false;

        let forward_roll_omega = -right * (speed / ball.radius) * 0.52;
        let side_rev_rate =
            cmd.spin.clamp(-1.0, 1.0) * (54.0 + power * 24.0) * perks.spin_scale();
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
            armor: if kind == ElfKind::Kingpin { 1 } else { 0 },
            cracker_fuse: None,
            cracker_detonated: false,
            crushed_by_avalanche: false,
            banked_hit: false,
        }
    }

    pub fn radius(&self) -> f32 {
        self.kind.radius()
    }

    pub fn com_y(&self) -> f32 {
        self.kind.com_y()
    }

    pub fn inv_mass(&self) -> f32 {
        1.0 / self.kind.mass()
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
        let m_ratio = self.kind.mass() / ELF_BASE_MASS;
        let i_xz = 0.052 * m_ratio * s * s;
        let i_y = 0.016 * m_ratio * s * s;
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
    pub throw_elapsed: f32,
    pub settle_timer: f32,
    pub impacts: u32,
    pub power_used: bool,
    pub oil: OilProfile,
    pub layout: LaneLayout,
    pub hazards: Vec<LaneHazard>,
    pub ramps: Vec<LaneRamp>,
    pub moguls: Vec<MogulBump>,
    boost_used: Vec<Vec<bool>>,
    standing_at_roll_start: usize,
    knocked_before_roll: Vec<bool>,
    cracker_chains_this_roll: u32,
    bank_hits_this_roll: u32,
    mid_air_power_this_roll: bool,
    kingpin_down_this_roll: bool,
    aftershock_cooldown: f32,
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
            throw_elapsed: 0.0,
            settle_timer: 0.0,
            impacts: 0,
            power_used: false,
            oil: StageId::WorkshopKickoff.oil_profile(),
            layout: StageId::WorkshopKickoff.layout(),
            hazards: Vec::new(),
            ramps: Vec::new(),
            moguls: Vec::new(),
            boost_used: Vec::new(),
            standing_at_roll_start: 10,
            knocked_before_roll: Vec::new(),
            cracker_chains_this_roll: 0,
            bank_hits_this_roll: 0,
            mid_air_power_this_roll: false,
            kingpin_down_this_roll: false,
            aftershock_cooldown: 0.0,
            next_ball_id: 1,
            events: Vec::new(),
            rng: Rng::new(seed),
        };
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        sim
    }

    pub fn load_stage(&mut self, stage: StageId, perks: PerkLoadout) {
        self.stage = stage;
        self.perks = perks;
        self.oil = stage.oil_profile();
        self.layout = stage.layout();
        self.hazards = stage.hazards();
        self.ramps = stage.ramps();
        self.moguls = stage.moguls();
        self.reset_rack();
    }

    pub fn set_selected_ball(&mut self, kind: BallKind) {
        self.selected_ball = kind;
        if self.phase == Phase::Aiming {
            self.balls = vec![Ball::at_start(self.start_x, self.selected_ball, &self.perks)];
        }
    }

    pub fn rails_enabled_for_stage(&self) -> bool {
        self.stage.has_pinball_rails() || self.perks.has_candy_rails()
    }

    pub fn rails_enabled_for_ball(&self, kind: BallKind) -> bool {
        self.rails_enabled_for_stage() || kind.has_built_in_rail_bounce()
    }

    pub fn primary_ball(&self) -> Option<&Ball> {
        self.balls.first()
    }

    pub fn can_trigger_power(&self) -> bool {
        if self.phase != Phase::Rolling || self.power_used {
            return false;
        }
        self.balls
            .first()
            .is_some_and(|b| b.launched && !b.in_gutter && b.pos.z > self.layout.deck_end_z - 1.2)
    }

    pub fn surface_y_for_shadow(&self, x: f32, z: f32) -> f32 {
        if z < self.layout.deck_end_z {
            return self.layout.yonder_floor_y();
        }
        let local_x = x - self.layout.center_x(z);
        if local_x.abs() > PIT_HALF_WIDTH {
            return self.layout.yonder_floor_y();
        }
        let (sy, _, _) = self.layout.sample_surface(x, z, &self.moguls);
        sy
    }

    pub fn reset_rack(&mut self) {
        self.phase = Phase::Aiming;
        self.start_x = 0.0;
        self.balls = vec![Ball::at_start(self.start_x, self.selected_ball, &self.perks)];
        self.next_ball_id = 1;
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.power_used = false;
        self.cracker_chains_this_roll = 0;
        self.bank_hits_this_roll = 0;
        self.mid_air_power_this_roll = false;
        self.kingpin_down_this_roll = false;
        self.aftershock_cooldown = 0.0;
        self.events.clear();
        self.boost_used = vec![vec![false; self.hazards.len()]];

        self.elves.clear();
        let mut specs = self.stage.formation();

        // Apply Cracker Party perk: promote up to `extra_crackers` Regular elves into Cracker elves!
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
                if s.kind != ElfKind::Kingpin && golden_indices.len() < golden_target {
                    // Pick spread-out elves (every 3rd) so golden elves feel special!
                    if i % 3 == 1 || specs.len() <= 5 {
                        golden_indices.push(i);
                    }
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
        self.balls = vec![Ball::at_start(self.start_x, self.selected_ball, &self.perks)];
        self.next_ball_id = 1;
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.power_used = false;
        self.cracker_chains_this_roll = 0;
        self.bank_hits_this_roll = 0;
        self.mid_air_power_this_roll = false;
        self.kingpin_down_this_roll = false;
        self.aftershock_cooldown = 0.0;
        self.events.clear();
        self.boost_used = vec![vec![false; self.hazards.len()]];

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
        self.balls = vec![Ball::from_throw(cmd, self.selected_ball, &self.perks)];
        self.next_ball_id = 1;
        self.phase = Phase::Rolling;
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.power_used = false;
        self.cracker_chains_this_roll = 0;
        self.bank_hits_this_roll = 0;
        self.mid_air_power_this_roll = false;
        self.kingpin_down_this_roll = false;
        self.aftershock_cooldown = 0.0;
        self.events.clear();
        self.boost_used = vec![vec![false; self.hazards.len()]];
    }

    /// 5th-tap Mid-Roll Super Power! Returns `true` if successfully fired.
    pub fn trigger_power(&mut self) -> bool {
        if !self.can_trigger_power() {
            return false;
        }
        self.power_used = true;
        let primary = self.balls[0].clone();
        let mid_air = !primary.grounded && primary.pos.y > self.surface_y_for_shadow(primary.pos.x, primary.pos.z) + primary.radius + 0.12;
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
                // Split into 3 (or 5 / 7 with MegaSplit!) live rigid-body bowling balls!
                let total_balls = 3 + self.perks.extra_split_balls();
                let side_pairs = (total_balls - 1) / 2;
                let base_horiz = Vec3::new(primary.vel.x, 0.0, primary.vel.z);
                let speed = base_horiz.length().max(7.5);
                let base_angle = base_horiz.x.atan2(-base_horiz.z);

                // Keep center ball slightly brisker
                self.balls[0].vel.x = base_angle.sin() * speed * 1.05;
                self.balls[0].vel.z = -base_angle.cos() * speed * 1.05;

                for pair in 1..=side_pairs {
                    let spread = 0.20 * (pair as f32);
                    for sign in [-1.0_f32, 1.0_f32] {
                        let a = base_angle + sign * spread;
                        let mut clone = primary.clone();
                        clone.id = self.next_ball_id;
                        self.next_ball_id += 1;
                        clone.is_helper = true;
                        clone.radius = primary.radius * 0.88;
                        clone.base_radius = clone.radius;
                        clone.mass = primary.mass * 0.78;
                        clone.base_mass = clone.mass;
                        clone.pos.x += sign * (clone.radius * 1.45 * pair as f32);
                        clone.vel = Vec3::new(
                            a.sin() * speed * 1.04,
                            primary.vel.y.max(0.55),
                            -a.cos() * speed * 1.04,
                        );
                        clone.hit_elf_count = 0;
                        self.balls.push(clone);
                        self.boost_used.push(vec![false; self.hazards.len()]);
                    }
                }
            }
            BallKind::Avalanche => {
                // Mega Slam! Surge forward + instant seismic shockwave that pops nearby elves!
                let slam_radius = 2.45 * blast_scale;
                self.balls[0].vel.y = self.balls[0].vel.y.max(0.0) + 1.4;
                self.balls[0].vel.z -= 2.2;
                self.balls[0].radius = (self.balls[0].radius * 1.15).min(self.balls[0].base_radius * 1.75);
                self.balls[0].mass *= 1.25;
                let center = self.balls[0].pos;
                self.apply_radial_blast(center, slam_radius, 13.5 * blast_scale, true);
                self.events.push(SimEvent::ShockwaveSlam {
                    pos: center,
                    radius: slam_radius,
                });
                self.maybe_spawn_mega_split_helpers(&primary);
            }
            BallKind::CrackerBomb => {
                // Festive explosive blast right where the ball is!
                let blast_radius = 2.85 * blast_scale;
                self.balls[0].exploded = true;
                let center = self.balls[0].pos;
                self.apply_radial_blast(center, blast_radius, 17.5 * blast_scale, false);
                self.events.push(SimEvent::BombExploded {
                    pos: center,
                    radius: blast_radius,
                });
                self.maybe_spawn_mega_split_helpers(&primary);
            }
            BallKind::StarPinball => {
                // Magnet Snap! Lock onto the nearest standing elf cluster and slingshot into it!
                let target_pos = self.find_magnet_target(primary.pos);
                let to_target = Vec3::new(target_pos.x - primary.pos.x, 0.0, target_pos.z - primary.pos.z);
                let dir = if to_target.length_squared() > 0.01 {
                    to_target.normalize()
                } else {
                    Vec3::NEG_Z
                };
                let speed = Vec3::new(primary.vel.x, 0.0, primary.vel.z).length().max(9.5) * 1.28;
                self.balls[0].vel.x = dir.x * speed;
                self.balls[0].vel.z = dir.z * speed;
                self.balls[0].vel.y = self.balls[0].vel.y.max(0.35);
                self.maybe_spawn_mega_split_helpers(&primary);
            }
        }
        true
    }

    fn maybe_spawn_mega_split_helpers(&mut self, primary: &Ball) {
        let extra = self.perks.extra_split_balls();
        if extra == 0 {
            return;
        }
        let speed = Vec3::new(primary.vel.x, 0.0, primary.vel.z).length().max(8.0);
        let base_angle = primary.vel.x.atan2(-primary.vel.z);
        for sign in [-1.0_f32, 1.0_f32] {
            let a = base_angle + sign * 0.24;
            let mut helper = primary.clone();
            helper.id = self.next_ball_id;
            self.next_ball_id += 1;
            helper.is_helper = true;
            helper.exploded = true; // helper orbs don't double-detonate
            helper.radius = BALL_RADIUS * 0.78;
            helper.base_radius = helper.radius;
            helper.mass = BALL_MASS * 0.62;
            helper.base_mass = helper.mass;
            helper.pos.x += sign * 0.28;
            helper.vel = Vec3::new(a.sin() * speed, 0.7, -a.cos() * speed);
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
            // Prefer standing elves still ahead of the ball (or closest overall)
            let dz = ball_pos.z - elf.com.z;
            let dist = (elf.com - ball_pos).length();
            let score = if dz > -0.6 { dist } else { dist + 12.0 };
            if best.is_none_or(|(b, _)| score < b) {
                best = Some((score, elf.com));
            }
        }
        best.map(|(_, p)| p)
            .unwrap_or(Vec3::new(self.layout.pin_deck_x(), self.layout.deck_y(), self.layout.head_pin_z))
    }

    fn apply_radial_blast(&mut self, center: Vec3, radius: f32, strength: f32, is_avalanche: bool) {
        let mut hit_kingpin_pos = None;
        for elf in &mut self.elves {
            if elf.removed {
                continue;
            }
            let diff = elf.com - center;
            let dist = diff.length();
            if dist > radius {
                continue;
            }
            let falloff = (1.0 - dist / radius).clamp(0.18, 1.0);
            let horiz_dir = Vec3::new(diff.x, 0.0, diff.z - 0.15).normalize_or_zero();
            let dir = (horiz_dir * 0.78 + Vec3::new(0.0, 0.62, 0.0)).normalize();

            // Direct blast shatters Kingpin crown immediately and still topples him!
            if elf.kind == ElfKind::Kingpin && elf.armor > 0 {
                elf.armor = 0;
                hit_kingpin_pos = Some(elf.com + Vec3::new(0.0, 0.55, 0.0));
            }

            let impulse = dir * (strength * falloff);
            let high_pt = elf.com + Vec3::new(0.0, elf.com_y() * 0.65, 0.0);
            elf.apply_impulse(impulse, high_pt);
            elf.hit = true;
            if is_avalanche && elf.kind == ElfKind::Heavy {
                elf.crushed_by_avalanche = true;
            }
            if elf.kind == ElfKind::Cracker && !elf.cracker_detonated && elf.cracker_fuse.is_none() {
                elf.cracker_fuse = Some(0.13);
            }
            self.impacts += 1;
        }
        if let Some(pos) = hit_kingpin_pos {
            self.events.push(SimEvent::KingpinCrownPop { pos });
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

    pub fn compute_roll_style_stats(&self) -> RollStyleStats {
        let mut elf_points = 0u32;
        let mut knocked = 0usize;
        let mut avalanche_crushes = 0u32;
        let mut golden_down = 0u32;
        let mut kingpin_down = false;

        for (i, elf) in self.elves.iter().enumerate() {
            let was_down = self.knocked_before_roll.get(i).copied().unwrap_or(false);
            let now_down = elf.knocked || elf.removed;
            if !was_down && now_down {
                knocked += 1;
                elf_points += elf.kind.points();
                if elf.is_golden {
                    golden_down += 1;
                }
                if elf.kind == ElfKind::Kingpin {
                    kingpin_down = true;
                }
                if elf.crushed_by_avalanche {
                    avalanche_crushes += 1;
                }
            }
        }

        let multi_ball_hits = self
            .balls
            .iter()
            .filter(|b| b.hit_elf_count > 0)
            .count() as u32;

        RollStyleStats {
            elf_points,
            knocked,
            remaining: self.standing_count(),
            cracker_chains: self.cracker_chains_this_roll,
            bank_shots: self.bank_hits_this_roll,
            multi_ball_hits,
            avalanche_crushes,
            mid_air_power: self.mid_air_power_this_roll,
            kingpin_down: kingpin_down || self.kingpin_down_this_roll,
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

        let emit_audio = self.phase == Phase::Rolling;
        let sub_dt = dt * 0.5;
        let oil = self.oil;
        let layout = self.layout;
        let snow_mult = self.stage.snow_growth_mult();
        let stage_rails = self.rails_enabled_for_stage();

        for _ in 0..2 {
            // 1. Step every live bowling ball!
            for b_idx in 0..self.balls.len() {
                let rails = stage_rails || self.balls[b_idx].kind.has_built_in_rail_bounce();
                let had_impacts = self.balls[b_idx].hit_elf_count > 0;
                if let Some(ev) = step_ball_physics(
                    &mut self.balls[b_idx],
                    sub_dt,
                    had_impacts,
                    oil,
                    layout,
                    &self.ramps,
                    &self.moguls,
                    rails,
                    snow_mult,
                ) {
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

            // 4. Ball-elf collisions (plus CrackerBomb auto-detonate & Aftershock!)
            self.resolve_ball_elf_collisions(emit_audio);

            // 5. Elf rigid-body integration, cracker fuses, elf-elf domino chains, floor/walls!
            self.step_elves(sub_dt);
            self.tick_cracker_fuses(sub_dt, emit_audio);
            self.resolve_elf_elf_collisions(emit_audio);
            self.resolve_elf_floor_and_walls(sub_dt);
        }

        if self.phase != Phase::Rolling {
            return;
        }

        self.throw_elapsed += dt;
        self.update_knocked_flags();

        let all_balls_done = self.balls.iter().all(|b| {
            b.pos.z < self.layout.deck_end_z - 1.8 || b.vel.length() < 0.30
        });

        let any_fuse_lit = self
            .elves
            .iter()
            .any(|e| !e.removed && e.cracker_fuse.is_some());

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

        let max_roll_time = if self.layout.is_sloped() { 5.8 } else { 4.9 };
        let calm = all_balls_done
            && !any_fuse_lit
            && max_deck_lin < 0.34
            && max_deck_ang < 0.85
            && !any_wobbling;
        if calm || self.throw_elapsed > max_roll_time {
            self.settle_timer += dt;
            if self.settle_timer >= 0.40 || self.throw_elapsed > max_roll_time + 0.55 {
                self.phase = Phase::Result;
            }
        } else {
            self.settle_timer = 0.0;
        }
    }

    fn update_dodger_elves(&mut self) {
        let deck_x = self.layout.pin_deck_x();
        let max_offset = LANE_HALF_WIDTH - 0.14;
        for elf in &mut self.elves {
            if elf.removed || elf.hit || elf.knocked || elf.kind != ElfKind::Dodger || elf.dodge_amp <= 0.0 {
                continue;
            }
            let offset = (self.elapsed * elf.dodge_speed + elf.idle_phase).sin() * elf.dodge_amp;
            let x = (elf.home_pos.x + offset).clamp(deck_x - max_offset, deck_x + max_offset);
            elf.com.x = x;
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
        let elapsed = self.elapsed;
        let layout = self.layout;
        for b_idx in 0..self.balls.len() {
            if self.balls[b_idx].in_gutter {
                continue;
            }
            for (h_idx, h) in self.hazards.iter().enumerate() {
                let hx = h.world_x(&layout, elapsed);
                let hz = h.z;
                match h.kind {
                    HazardKind::TurboBoost => {
                        let used = self
                            .boost_used
                            .get(b_idx)
                            .and_then(|row| row.get(h_idx))
                            .copied()
                            .unwrap_or(false);
                        if used {
                            continue;
                        }
                        let ball = &mut self.balls[b_idx];
                        if (ball.pos.x - hx).abs() < h.radius + ball.radius * 0.5
                            && (ball.pos.z - hz).abs() < h.half_len_z
                            && ball.grounded
                        {
                            if let Some(row) = self.boost_used.get_mut(b_idx) {
                                if let Some(u) = row.get_mut(h_idx) {
                                    *u = true;
                                }
                            }
                            let horiz = Vec3::new(ball.vel.x, 0.0, ball.vel.z);
                            let dir = if horiz.length_squared() > 0.01 {
                                horiz.normalize()
                            } else {
                                Vec3::NEG_Z
                            };
                            ball.vel += dir * 3.9;
                            self.events.push(SimEvent::BoostPad {
                                pos: Vec3::new(hx, ball.pos.y, hz),
                            });
                        }
                    }
                    HazardKind::PeppermintBumper | HazardKind::CrystalBumper => {
                        let ball = &mut self.balls[b_idx];
                        let rest = if ball.kind == BallKind::StarPinball { 1.02 } else { 0.90 };
                        let min_pop = if ball.kind == BallKind::StarPinball { 5.8 } else { 4.8 };
                        if let Some(strength) =
                            collide_ball_with_bumper(ball, hx, hz, h.radius, 0.0, rest, min_pop)
                        {
                            self.events.push(SimEvent::BumperHit {
                                intensity: (strength / 12.0).clamp(0.25, 1.0),
                                pos: Vec3::new(hx, ball.pos.y + 0.08, hz),
                            });
                        }
                    }
                    HazardKind::MovingGift => {
                        let ball = &mut self.balls[b_idx];
                        let hvx = h.world_vx(elapsed);
                        if let Some(strength) =
                            collide_ball_with_bumper(ball, hx, hz, h.radius, hvx, 0.78, 3.6)
                        {
                            self.events.push(SimEvent::BumperHit {
                                intensity: (strength / 12.0).clamp(0.25, 1.0),
                                pos: Vec3::new(hx, ball.pos.y + 0.08, hz),
                            });
                        }
                    }
                }
            }
        }
    }

    fn resolve_ball_elf_collisions(&mut self, emit_events: bool) {
        let mut auto_bomb_pos: Option<Vec3> = None;
        let mut aftershock_centers: Vec<Vec3> = Vec::new();
        let aftershock_lvl = self.perks.aftershock_level();

        for b_idx in 0..self.balls.len() {
            let ball_inv_m = self.balls[b_idx].inv_mass();
            let ball_inv_i = self.balls[b_idx].inv_inertia();
            let ball_kind = self.balls[b_idx].kind;
            let ball_radius = self.balls[b_idx].radius;
            let ball_is_big_avalanche =
                ball_kind == BallKind::Avalanche && ball_radius >= self.balls[b_idx].base_radius * 1.18;
            let ball_banked = self.balls[b_idx].banked_off_rail;

            for elf in &mut self.elves {
                if elf.removed {
                    continue;
                }
                let (seg_a, seg_b) = elf.capsule_segment();
                let ball = &mut self.balls[b_idx];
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
                let ang_term_ball = (r_ball.cross(normal) * ball_inv_i)
                    .cross(r_ball)
                    .dot(normal);
                let ang_term_elf = (inv_i_elf * r_elf.cross(normal))
                    .cross(r_elf)
                    .dot(normal);

                let restitution = if ball_kind == BallKind::StarPinball { 0.72 } else { 0.62 };
                let denom = inv_mass_sum + ang_term_ball + ang_term_elf;
                let j_mag = -(1.0 + restitution) * vn / denom.max(1e-5);
                let j_normal = normal * j_mag;

                let tangent_vel = rel_vel - normal * vn;
                let t_speed = tangent_vel.length();
                let j_friction = if t_speed > 1e-4 {
                    let t_dir = tangent_vel / t_speed;
                    let t_ang_ball = (r_ball.cross(t_dir) * ball_inv_i)
                        .cross(r_ball)
                        .dot(t_dir);
                    let t_ang_elf = (inv_i_elf * r_elf.cross(t_dir)).cross(r_elf).dot(t_dir);
                    let jt = (-t_speed / (inv_mass_sum + t_ang_ball + t_ang_elf).max(1e-5))
                        .clamp(-0.28 * j_mag, 0.28 * j_mag);
                    t_dir * jt
                } else {
                    Vec3::ZERO
                };

                let mut total_j = j_normal + j_friction;

                // Kingpin's golden crown absorbs part of a light hit (pops off crown!),
                // whereas a massive Avalanche or fast direct hit knocks the crown AND topples him!
                let hit_strength = (-vn).min(18.0);
                if elf.kind == ElfKind::Kingpin && elf.armor > 0 {
                    elf.armor = 0;
                    if emit_events {
                        self.events.push(SimEvent::KingpinCrownPop {
                            pos: elf.com + Vec3::new(0.0, 0.55, 0.0),
                        });
                    }
                    if !ball_is_big_avalanche && hit_strength < 11.5 {
                        total_j *= 0.52;
                    }
                }

                // Avalanche snowball crushes Heavy Bakers with bonus plow-through momentum!
                if ball_is_big_avalanche && elf.kind == ElfKind::Heavy {
                    total_j *= 1.35;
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
                if elf.kind == ElfKind::Cracker && !elf.cracker_detonated && elf.cracker_fuse.is_none() {
                    elf.cracker_fuse = Some(0.13);
                }

                // CrackerBomb auto-detonates on its first crisp elf collision if not manually triggered!
                if ball_kind == BallKind::CrackerBomb && !ball.exploded && hit_strength > 2.2 {
                    ball.exploded = true;
                    self.power_used = true;
                    auto_bomb_pos = Some(ball.pos);
                }

                elf.hit = true;
                ball.hit_elf_count += 1;
                self.impacts += 1;

                if aftershock_lvl > 0 && self.aftershock_cooldown <= 0.0 && hit_strength > 3.2 {
                    aftershock_centers.push(elf.com);
                    self.aftershock_cooldown = 0.22;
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

        if let Some(pos) = auto_bomb_pos {
            let blast_radius = 2.45 * self.perks.blast_scale();
            self.apply_radial_blast(pos, blast_radius, 15.0 * self.perks.blast_scale(), false);
            if emit_events {
                self.events.push(SimEvent::BombExploded {
                    pos,
                    radius: blast_radius,
                });
            }
        }

        for center in aftershock_centers {
            let r = 1.25 + 0.25 * (aftershock_lvl as f32);
            let s = 4.2 + 1.8 * (aftershock_lvl as f32);
            self.apply_radial_blast(center, r, s, false);
        }
    }

    fn tick_cracker_fuses(&mut self, dt: f32, emit_events: bool) {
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
        for pos in detonations {
            self.cracker_chains_this_roll += 1;
            let radius = 1.95 * blast_scale;
            self.apply_radial_blast(pos, radius, 12.8 * blast_scale, false);
            if emit_events {
                self.events.push(SimEvent::CrackerExploded { pos, radius });
            }
        }
    }

    fn step_elves(&mut self, dt: f32) {
        for elf in &mut self.elves {
            if elf.removed || (!elf.hit && !elf.knocked) {
                continue;
            }
            elf.vel.y -= GRAVITY * dt;
            elf.com += elf.vel * dt;

            let air_lin = (1.0 - 0.14 * dt).max(0.0);
            let air_ang = (1.0 - 0.28 * dt).max(0.0);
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
                let restitution = 0.56;
                let j_mag = (-(1.0 + restitution) * vn / denom.max(1e-5)) * chain_mult;
                let j_vec = normal * j_mag;

                a.apply_impulse(-j_vec, contact);
                b.apply_impulse(j_vec, contact);
                a.hit = true;
                b.hit = true;

                if a.kind == ElfKind::Cracker && !a.cracker_detonated && a.cracker_fuse.is_none() && (-vn) > 0.9 {
                    a.cracker_fuse = Some(0.14);
                }
                if b.kind == ElfKind::Cracker && !b.cracker_detonated && b.cracker_fuse.is_none() && (-vn) > 0.9 {
                    b.cracker_fuse = Some(0.14);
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
            let on_deck = elf.com.z >= self.layout.deck_end_z && local_x.abs() <= PIT_HALF_WIDTH;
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
                        let e = if v_pt.y.abs() < 0.8 { 0.05 } else { 0.24 };
                        let jn = -(1.0 + e) * v_pt.y / (elf.inv_mass() + ang_term).max(1e-5);
                        elf.apply_impulse(n * jn, pt);

                        let vt = Vec3::new(v_pt.x, 0.0, v_pt.z);
                        let vt_len = vt.length();
                        if vt_len > 1e-4 {
                            let t_dir = vt / vt_len;
                            let t_ang = (inv_i * r.cross(t_dir)).cross(r).dot(t_dir);
                            let mu = if on_deck { 0.56 } else { 0.42 };
                            let jt = (-vt_len / (elf.inv_mass() + t_ang).max(1e-5))
                                .clamp(-mu * jn, mu * jn);
                            elf.apply_impulse(t_dir * jt, pt);
                        }
                    }
                }
            }

            // Righting torque for lightly nudged standing elves (Heavies and Kingpin resist tilting even better!)
            let tilt_cos = up.y;
            let righting_threshold = match elf.kind {
                ElfKind::Kingpin => 0.72,
                ElfKind::Heavy => 0.76,
                _ => 0.86,
            };
            if !elf.knocked && on_deck && tilt_cos > righting_threshold && base_pt.y < deck_y + 0.09 {
                let axis = up.cross(Vec3::Y);
                let strength = match elf.kind {
                    ElfKind::Kingpin => 16.0,
                    ElfKind::Heavy => 14.0,
                    _ => 11.0,
                };
                elf.ang_vel += axis * (strength * dt);
                elf.ang_vel *= (1.0 - 2.6 * dt).max(0.0);
                elf.vel.x *= (1.0 - 3.0 * dt).max(0.0);
                elf.vel.z *= (1.0 - 3.0 * dt).max(0.0);
            }

            if elf.com.y <= floor_y + rad * 1.15 && elf.vel.length() < 0.16 && elf.ang_vel.length() < 0.35 {
                elf.vel *= (1.0 - 6.0 * dt).max(0.0);
                elf.ang_vel *= (1.0 - 6.0 * dt).max(0.0);
            }
        }
    }

    fn update_knocked_flags(&mut self) {
        let deck_y = self.layout.deck_y();
        let mut newly_down_kingpin: Option<Vec3> = None;

        for elf in &mut self.elves {
            if elf.removed || elf.knocked {
                continue;
            }
            let up_y = (elf.rot * Vec3::Y).y;
            let local_x = elf.com.x - self.layout.center_x(elf.com.z);
            let off_deck = elf.com.z < self.layout.deck_end_z - 0.12 || local_x.abs() > PIT_HALF_WIDTH;
            let displaced = Vec3::new(elf.com.x - elf.home_pos.x, 0.0, elf.com.z - elf.home_pos.z).length() > 0.72;
            let tipped = up_y < 0.56 || elf.com.y < deck_y + elf.radius() * 1.15;
            if tipped || off_deck || displaced {
                elf.knocked = true;
                if elf.kind == ElfKind::Kingpin {
                    newly_down_kingpin = Some(elf.com);
                }
            }
        }
        if let Some(pos) = newly_down_kingpin {
            self.kingpin_down_this_roll = true;
            self.events.push(SimEvent::KingpinDown { pos });
        }
    }

    /// Predict the ball path using the real lane physics (curves, ramps, moguls, AND pinball bank rails!).
    pub fn preview_trajectory(&self, cmd: ThrowCommand) -> Vec<Vec3> {
        let mut sim_ball = Ball::from_throw(cmd, self.selected_ball, &self.perks);
        let mut points = Vec::with_capacity(48);
        let dt = 0.014;
        let stop_z = self.layout.head_pin_z - 0.4;
        let rails = self.rails_enabled_for_ball(self.selected_ball);
        let snow_mult = self.stage.snow_growth_mult();

        for step_idx in 0..220 {
            let _ = step_ball_physics(
                &mut sim_ball,
                dt,
                false,
                self.oil,
                self.layout,
                &self.ramps,
                &self.moguls,
                rails,
                snow_mult,
            );
            if step_idx % 4 == 0 {
                let (sy, _, _) = self.layout.sample_surface(sim_ball.pos.x, sim_ball.pos.z, &self.moguls);
                let dot_y = (sim_ball.pos.y - sim_ball.radius + 0.025).max(sy + 0.025);
                points.push(Vec3::new(sim_ball.pos.x, dot_y, sim_ball.pos.z));
            }
            if sim_ball.pos.z <= stop_z || sim_ball.in_gutter || sim_ball.vel.length() < 0.4 {
                break;
            }
        }
        points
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
    rails_enabled: bool,
    snow_growth_mult: f32,
) -> Option<SimEvent> {
    let mut event: Option<SimEvent> = None;
    let prev_pos = ball.pos;

    ball.vel.y -= GRAVITY * dt;
    ball.pos += ball.vel * dt;

    let lane_cx = layout.center_x(ball.pos.z);
    let local_x = ball.pos.x - lane_cx;
    let over_yonder = ball.pos.z < layout.deck_end_z;

    let (base_y, base_dh_dx, base_dh_dz) = if over_yonder {
        (layout.yonder_floor_y(), 0.0, 0.0)
    } else {
        layout.sample_surface(ball.pos.x, ball.pos.z, moguls)
    };

    // Launch ramps!
    let mut ramp_hit: Option<(usize, f32, f32)> = None;
    if !ball.in_gutter && !over_yonder {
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
            if let Some(ramp) = ramps.get(prev_idx) {
                if ball.pos.z < ramp.z_end + 0.06 && ball.vel.z < -2.2 {
                    let slope_up = 2.0 * ramp.height / ramp.length();
                    let launch_vy = ((-ball.vel.z) * slope_up * 1.15).clamp(2.8, 5.4);
                    ball.vel.y = ball.vel.y.max(launch_vy);
                    ball.grounded = false;
                    event = Some(SimEvent::RampLaunch { pos: ball.pos });
                }
            }
            ball.on_ramp_idx = None;
        }
    }

    // Gutter vs Pinball Bank-Shot Rails!
    if !over_yonder && ball.pos.z < 0.4 && ball.pos.z > layout.deck_end_z && !ball.in_gutter {
        let on_lane_height = ball.pos.y <= base_y + ball.radius + 0.30;
        if rails_enabled {
            let max_x = LANE_HALF_WIDTH - ball.radius * 0.92;
            if local_x.abs() > max_x && on_lane_height {
                let side = local_x.signum();
                ball.pos.x = lane_cx + side * max_x;
                let slope_x = layout.center_dx_dz(ball.pos.z);
                let vn = ball.vel.x * side - ball.vel.z * slope_x * side;
                if vn > 0.0 {
                    let bounce_rest = if ball.kind == BallKind::StarPinball { 0.96 } else { 0.88 };
                    ball.vel.x -= side * (1.0 + bounce_rest) * vn;
                    // Subtle energetic rail kick forward so bank shots stay lively!
                    ball.vel.z = (ball.vel.z - 0.35).min(ball.vel.z);
                    ball.banked_off_rail = true;
                    event = Some(SimEvent::RailBank {
                        intensity: (vn / 6.0).clamp(0.3, 1.0),
                        pos: ball.pos,
                    });
                }
            }
        } else if !had_impacts && local_x.abs() > LANE_HALF_WIDTH + 0.04 && on_lane_height {
            ball.in_gutter = true;
            ball.gutter_side = local_x.signum();
            event = Some(SimEvent::GutterEntered);
        }
    }

    if ball.in_gutter && !over_yonder {
        let gutter_y = base_y - 0.065;
        let floor_y = gutter_y + ball.radius;
        if ball.pos.y <= floor_y {
            ball.pos.y = floor_y;
            if ball.vel.y < 0.0 {
                ball.vel.y = 0.0;
            }
            ball.grounded = true;
        }
        let target_x = lane_cx + ball.gutter_side * GUTTER_CENTER_X;
        let dx = target_x - ball.pos.x;
        let gutter_vx = layout.center_dx_dz(ball.pos.z) * ball.vel.z;
        ball.vel.x += (dx * 34.0 - (ball.vel.x - gutter_vx) * 9.0) * dt;
        ball.vel.z += -GRAVITY * base_dh_dz * dt;
        ball.vel.z *= (1.0 - 0.16 * dt).max(0.0);
        ball.ang_vel.x = ball.vel.z / ball.radius;
        ball.ang_vel.z *= (1.0 - 6.0 * dt).max(0.0);
    } else {
        let (surf_y, surf_dh_dx, surf_dh_dz, on_ramp) = if let Some((idx, ry, r_dz)) = ramp_hit {
            (ry, base_dh_dx, r_dz, Some(idx))
        } else {
            (base_y, base_dh_dx, base_dh_dz, None)
        };
        let surf_normal = Vec3::new(-surf_dh_dx, 1.0, -surf_dh_dz).normalize();
        let floor_y = surf_y + ball.radius;

        if ball.pos.y <= floor_y {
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

            // Slope & mogul gravity projection
            if surf_dh_dx.abs() > 1e-4 || surf_dh_dz.abs() > 1e-4 {
                let grav_vec = Vec3::new(0.0, -GRAVITY, 0.0);
                let tangent_g = grav_vec - surf_normal * grav_vec.dot(surf_normal);
                ball.vel += tangent_g * dt;
            }

            // Avalanche Snowball Growth while rolling on the lane!
            if ball.kind == BallKind::Avalanche && !over_yonder {
                let step_dist = Vec3::new(ball.pos.x - prev_pos.x, 0.0, ball.pos.z - prev_pos.z).length();
                ball.growth_dist += step_dist * snow_growth_mult;
                let grow_t = (ball.growth_dist / 13.5).clamp(0.0, 1.0);
                let target_r = ball.base_radius * (1.0 + 0.56 * grow_t);
                if target_r > ball.radius {
                    let dr = target_r - ball.radius;
                    ball.radius = target_r;
                    ball.pos.y += dr;
                    ball.mass = ball.base_mass * (1.0 + 1.55 * grow_t);
                }
            }

            // Skid -> Hook -> Roll Coulomb friction!
            let mu = if over_yonder {
                0.38
            } else if ball.pos.z > oil.oil_end_z {
                oil.oil_mu
            } else {
                oil.dry_mu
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

                let hook_scale = if !over_yonder && ball.pos.z <= oil.oil_end_z {
                    oil.hook_strength
                } else {
                    1.0
                };
                let accel = -slip_dir * dv;
                ball.vel.x += accel.x * hook_scale;
                ball.vel.z += accel.z;

                let delta_omega = r_contact.cross(accel * ball.mass) * ball.inv_inertia();
                ball.ang_vel += delta_omega;
            }

            let roll_drag = if over_yonder { 0.52 } else { 0.04 };
            ball.vel.x *= (1.0 - roll_drag * dt).max(0.0);
            ball.vel.z *= (1.0 - roll_drag * dt).max(0.0);
            ball.ang_vel.y *= (1.0 - 0.55 * dt).max(0.0);
        } else {
            ball.grounded = false;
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

fn collide_ball_with_bumper(
    ball: &mut Ball,
    hx: f32,
    hz: f32,
    h_radius: f32,
    hvx: f32,
    restitution: f32,
    min_bounce_speed: f32,
) -> Option<f32> {
    if ball.pos.y > 0.62 {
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

    fn run_to_settle(sim: &mut Bowling2Sim, trigger_at_z: Option<f32>) -> Vec<SimEvent> {
        let mut all_events = Vec::new();
        let mut triggered = false;
        for _ in 0..800 {
            if !triggered {
                if let Some(tz) = trigger_at_z {
                    if let Some(b) = sim.primary_ball() {
                        if b.pos.z <= tz {
                            sim.trigger_power();
                            triggered = true;
                        }
                    }
                }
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
        for _ in 0..40 {
            sim.step(1.0 / 120.0);
        }
        assert!(sim.trigger_power());
        assert_eq!(sim.balls.len(), 3);
        let _ = run_to_settle(&mut sim, None);
        assert!(sim.knocked_this_roll() >= 5, "3-way split should clear most of Workshop Kickoff");

        // With MegaSplit perk -> 5 balls!
        let mut perks = PerkLoadout::new();
        perks.add(PerkId::MegaSplit);
        sim.load_stage(StageId::FrostyTwinSplit, perks);
        sim.set_selected_ball(BallKind::TripleSplit);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.9,
            aim_angle: -0.05,
            spin: -0.4,
        });
        for _ in 0..40 {
            sim.step(1.0 / 120.0);
        }
        assert!(sim.trigger_power());
        assert_eq!(sim.balls.len(), 5);
    }

    #[test]
    fn avalanche_ball_physically_grows_down_the_lane() {
        let mut sim = Bowling2Sim::new(77);
        sim.load_stage(StageId::AvalancheAlpine, PerkLoadout::new());
        sim.set_selected_ball(BallKind::Avalanche);
        let initial_r = sim.balls[0].radius;
        let initial_m = sim.balls[0].mass;

        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.85,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let _ = run_to_settle(&mut sim, Some(-15.5));
        assert!(sim.balls[0].radius > initial_r * 1.35, "Avalanche ball should grow dramatically on Alpine run");
        assert!(sim.balls[0].mass > initial_m * 1.80, "Avalanche mass should grow as it rolls");
    }

    #[test]
    fn cracker_bomb_detonation_blasts_elves_and_chains_cracker_elves() {
        let mut sim = Bowling2Sim::new(101);
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        sim.set_selected_ball(BallKind::CrackerBomb);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.85,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, Some(-11.4));
        assert!(events.iter().any(|e| matches!(e, SimEvent::BombExploded { .. })));
        assert!(events.iter().any(|e| matches!(e, SimEvent::CrackerExploded { .. })));
        assert!(sim.knocked_this_roll() >= 8, "Bomb + Cracker Chain should demolish Workshop Kickoff");
    }

    #[test]
    fn star_pinball_bounces_off_rails_instead_of_guttering() {
        let mut sim = Bowling2Sim::new(13);
        sim.load_stage(StageId::WorkshopKickoff, PerkLoadout::new());
        sim.set_selected_ball(BallKind::StarPinball);
        // Aim sharply into the right wall!
        sim.launch(ThrowCommand {
            start_x: 0.45,
            power: 0.90,
            aim_angle: 0.24,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, Some(-9.5));
        assert!(events.iter().any(|e| matches!(e, SimEvent::RailBank { .. })));
        assert!(!sim.balls[0].in_gutter, "Star Pinball should never gutter");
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
    fn kingpin_citadel_has_boss_that_can_be_toppled() {
        let mut perks = PerkLoadout::new();
        perks.add(PerkId::BigBoom);
        perks.add(PerkId::GiantBoulder);
        let mut sim = Bowling2Sim::new(2026);
        sim.load_stage(StageId::KingpinCitadel, perks);
        assert!(sim.elves.iter().any(|e| e.kind == ElfKind::Kingpin));

        sim.set_selected_ball(BallKind::CrackerBomb);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.95,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, Some(-15.5));
        assert!(
            events.iter().any(|e| matches!(e, SimEvent::KingpinCrownPop { .. })),
            "Big Boom CrackerBomb should pop Kingpin's crown"
        );
        let stats = sim.compute_roll_style_stats();
        assert!(stats.kingpin_down, "Direct Big Boom blast should topple the Kingpin!");
        assert!(stats.knocked >= 8);
    }

    #[test]
    fn candy_launch_carnival_ramp_awards_mid_air_power() {
        let mut sim = Bowling2Sim::new(33);
        sim.load_stage(StageId::CandyLaunchCarnival, PerkLoadout::new());
        sim.set_selected_ball(BallKind::TripleSplit);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.92,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, Some(-6.3));
        assert!(events.iter().any(|e| matches!(e, SimEvent::RampLaunch { .. })));
        let stats = sim.compute_roll_style_stats();
        assert!(stats.mid_air_power, "Triggering split right after ramp launch should earn Mid-Air Power!");
    }

    #[test]
    fn candy_rails_perk_prevents_guttering_on_open_stage() {
        let mut perks = PerkLoadout::new();
        perks.add(PerkId::CandyRails);
        let mut sim = Bowling2Sim::new(55);
        sim.load_stage(StageId::WorkshopKickoff, perks);
        sim.set_selected_ball(BallKind::TripleSplit);
        sim.launch(ThrowCommand {
            start_x: 0.55,
            power: 0.90,
            aim_angle: 0.24,
            spin: 0.0,
        });
        let events = run_to_settle(&mut sim, None);
        assert!(events.iter().any(|e| matches!(e, SimEvent::RailBank { .. })));
        assert!(!sim.balls[0].in_gutter);
    }

    #[test]
    fn all_six_stages_and_four_balls_settle_without_nans() {
        for &stage in &StageId::ALL {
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
                assert!(!preview.is_empty());
                assert!(preview.iter().all(|p| p.is_finite()));

                sim.launch(cmd);
                let _ = run_to_settle(&mut sim, Some(stage.layout().head_pin_z + 2.0));
                assert_eq!(sim.phase, Phase::Result, "stage {stage:?} with {ball:?} did not settle");
                assert!(sim.balls.iter().all(|b| b.pos.is_finite() && b.vel.is_finite()));
                assert!(sim.elves.iter().all(|e| e.com.is_finite() && e.rot.is_finite()));
            }
        }
    }
}
