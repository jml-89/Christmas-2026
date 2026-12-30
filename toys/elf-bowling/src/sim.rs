use engine::sim::Rng;
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::levels::{AlleyId, HazardKind, LaneHazard, LaneLayout, LaneRamp, MogulBump, OilProfile};

pub const LANE_HALF_WIDTH: f32 = 0.92;
pub const GUTTER_CENTER_X: f32 = 1.12;
pub const LANE_START_Z: f32 = 1.4;
pub const BALL_START_Z: f32 = 0.75;
pub const OIL_END_Z: f32 = -6.5;
pub const HEAD_PIN_Z: f32 = -12.2;
pub const DECK_END_Z: f32 = -14.05;
pub const PIT_BACK_Z: f32 = -14.85;
pub const PIT_HALF_WIDTH: f32 = 1.32;

pub const BALL_RADIUS: f32 = 0.165;
pub const BALL_MASS: f32 = 6.8; // ~15 lb bowling ball
pub const BALL_INV_MASS: f32 = 1.0 / BALL_MASS;
pub const BALL_INERTIA: f32 = 0.4 * BALL_MASS * BALL_RADIUS * BALL_RADIUS;
pub const BALL_INV_INERTIA: f32 = 1.0 / BALL_INERTIA;

pub const ELF_RADIUS: f32 = 0.132;
pub const ELF_HEIGHT: f32 = 0.68;
pub const ELF_COM_Y: f32 = 0.255;
pub const ELF_MASS: f32 = 1.55;
pub const ELF_INV_MASS: f32 = 1.0 / ELF_MASS;
const ELF_I_XZ: f32 = 0.052;
const ELF_I_Y: f32 = 0.016;
const ELF_INV_INERTIA_LOCAL: Vec3 = Vec3::new(1.0 / ELF_I_XZ, 1.0 / ELF_I_Y, 1.0 / ELF_I_XZ);

const ELF_SEG_A_Y: f32 = 0.135;
const ELF_SEG_B_Y: f32 = 0.54;

pub const PIN_DX: f32 = 0.44;
pub const PIN_DZ: f32 = 0.39;

const GRAVITY: f32 = 9.81 * 1.18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Aiming,
    Rolling,
    Result,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    BallLanded { intensity: f32 },
    BallElfHit { intensity: f32, elf_id: usize },
    ElfElfHit { intensity: f32 },
    KickbackHit { intensity: f32 },
    BumperHit { intensity: f32, pos: Vec3 },
    BoostPad { pos: Vec3 },
    RampLaunch { pos: Vec3 },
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
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    pub ang_vel: Vec3,
    pub in_gutter: bool,
    pub gutter_side: f32,
    pub launched: bool,
    pub grounded: bool,
}

impl Ball {
    pub fn at_start(start_x: f32) -> Self {
        Self {
            pos: Vec3::new(start_x.clamp(-0.62, 0.62), BALL_RADIUS, BALL_START_Z),
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            in_gutter: false,
            gutter_side: 0.0,
            launched: false,
            grounded: true,
        }
    }

    fn from_throw(cmd: ThrowCommand) -> Self {
        let mut ball = Self::at_start(cmd.start_x);
        let power = cmd.power.clamp(0.0, 1.0);
        let speed = 6.8 + power * 7.6;
        let angle = cmd.aim_angle.clamp(-0.34, 0.34);
        let fwd = Vec3::new(angle.sin(), 0.0, -angle.cos());
        let right = Vec3::new(angle.cos(), 0.0, angle.sin());

        ball.pos.y = BALL_RADIUS + 0.065 + power * 0.045;
        ball.vel = fwd * speed + Vec3::new(0.0, 0.45 + power * 0.25, 0.0);
        ball.grounded = false;

        let forward_roll_omega = -right * (speed / BALL_RADIUS) * 0.52;
        let side_rev_rate = cmd.spin.clamp(-1.0, 1.0) * (54.0 + power * 24.0);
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
}

impl ElfPin {
    fn new(id: usize, x: f32, floor_y: f32, z: f32, idle_phase: f32, variant: u8) -> Self {
        let home = Vec3::new(x, floor_y, z);
        Self {
            id,
            home_pos: home,
            com: Vec3::new(x, floor_y + ELF_COM_Y, z),
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            knocked: false,
            hit: false,
            removed: false,
            idle_phase,
            variant,
        }
    }

    pub fn center_of_mass(&self) -> Vec3 {
        self.com
    }

    pub fn boots_pos(&self) -> Vec3 {
        self.com - self.rot * Vec3::new(0.0, ELF_COM_Y, 0.0)
    }

    pub fn render_transform(&self) -> Mat4 {
        Mat4::from_translation(self.com)
            * Mat4::from_quat(self.rot)
            * Mat4::from_translation(Vec3::new(0.0, -ELF_COM_Y, 0.0))
    }

    fn world_inv_inertia(&self) -> Mat3 {
        let r = Mat3::from_quat(self.rot);
        let inv_local = Mat3::from_diagonal(ELF_INV_INERTIA_LOCAL);
        r * inv_local * r.transpose()
    }

    fn capsule_segment(&self) -> (Vec3, Vec3) {
        let up = self.rot * Vec3::Y;
        let a = self.com + up * (ELF_SEG_A_Y - ELF_COM_Y);
        let b = self.com + up * (ELF_SEG_B_Y - ELF_COM_Y);
        (a, b)
    }

    fn velocity_at(&self, world_point: Vec3) -> Vec3 {
        self.vel + self.ang_vel.cross(world_point - self.com)
    }

    fn apply_impulse(&mut self, j: Vec3, world_point: Vec3) {
        let r = world_point - self.com;
        self.vel += j * ELF_INV_MASS;
        self.ang_vel += self.world_inv_inertia() * r.cross(j);
    }
}

#[derive(Clone, Debug)]
pub struct BowlingSim {
    pub phase: Phase,
    pub ball: Ball,
    pub elves: Vec<ElfPin>,
    pub start_x: f32,
    pub elapsed: f32,
    pub throw_elapsed: f32,
    pub settle_timer: f32,
    pub impacts: u32,
    pub oil: OilProfile,
    pub layout: LaneLayout,
    pub hazards: Vec<LaneHazard>,
    pub ramps: Vec<LaneRamp>,
    pub moguls: Vec<MogulBump>,
    on_ramp_idx: Option<usize>,
    ski_launched: bool,
    boost_used: Vec<bool>,
    standing_at_roll_start: usize,
    events: Vec<SimEvent>,
    rng: Rng,
}

impl BowlingSim {
    pub fn new(seed: u64) -> Self {
        let mut sim = Self {
            phase: Phase::Aiming,
            ball: Ball::at_start(0.0),
            elves: Vec::with_capacity(10),
            start_x: 0.0,
            elapsed: 0.0,
            throw_elapsed: 0.0,
            settle_timer: 0.0,
            impacts: 0,
            oil: OilProfile::default(),
            layout: LaneLayout::default(),
            hazards: Vec::new(),
            ramps: Vec::new(),
            moguls: Vec::new(),
            on_ramp_idx: None,
            ski_launched: false,
            boost_used: Vec::new(),
            standing_at_roll_start: 10,
            events: Vec::new(),
            rng: Rng::new(seed),
        };
        sim.reset_rack();
        sim
    }

    pub fn set_alley(&mut self, alley: AlleyId) {
        self.oil = alley.oil_profile();
        self.layout = alley.layout();
        self.hazards = alley.hazards();
        self.ramps = alley.ramps();
        self.moguls = alley.moguls();
        self.on_ramp_idx = None;
        self.ski_launched = false;
        self.boost_used = vec![false; self.hazards.len()];
        self.reset_rack();
    }

    pub fn set_oil_profile(&mut self, oil: OilProfile) {
        self.oil = oil;
    }

    /// Ground height directly below `(x, z)` for crisp planar shadow projection across flat decks,
    /// downhill mogul slopes, ski-jump chasms, and outer snowy valleys.
    pub fn surface_y_for_shadow(&self, x: f32, z: f32) -> f32 {
        if z < self.layout.deck_end_z {
            return self.layout.yonder_floor_y();
        }
        let local_x = x - self.layout.center_x(z);
        if local_x.abs() > PIT_HALF_WIDTH {
            return self.layout.yonder_floor_y();
        }
        if let Some((sy, _, _)) = self.layout.sample_surface(x, z, &self.moguls) {
            sy
        } else {
            self.layout.yonder_floor_y()
        }
    }

    pub fn reset_rack(&mut self) {
        self.phase = Phase::Aiming;
        self.start_x = 0.0;
        self.ball = Ball::at_start(self.start_x);
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.on_ramp_idx = None;
        self.ski_launched = false;
        self.events.clear();
        self.boost_used = vec![false; self.hazards.len()];

        self.elves.clear();
        let mut id = 0;
        let head_z = self.layout.head_pin_z;
        let deck_x = self.layout.pin_deck_x();
        let deck_y = self.layout.deck_y();
        for row in 0..4 {
            let count = row + 1;
            let z = head_z - (row as f32) * PIN_DZ;
            let row_width = (count - 1) as f32 * PIN_DX;
            for col in 0..count {
                let x = deck_x - row_width * 0.5 + (col as f32) * PIN_DX;
                let phase = self.rng.range_f32(0.0, std::f32::consts::TAU);
                let variant = crate::personality::profile_for(id).archetype;
                self.elves.push(ElfPin::new(id, x, deck_y, z, phase, variant));
                id += 1;
            }
        }
        self.standing_at_roll_start = self.elves.len();
    }

    pub fn prepare_next_roll(&mut self, full_rack: bool) {
        if full_rack {
            self.reset_rack();
            return;
        }

        self.phase = Phase::Aiming;
        self.start_x = 0.0;
        self.ball = Ball::at_start(self.start_x);
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.on_ramp_idx = None;
        self.ski_launched = false;
        self.events.clear();
        self.boost_used = vec![false; self.hazards.len()];

        let deck_y = self.layout.deck_y();
        for elf in &mut self.elves {
            if elf.knocked || elf.removed {
                elf.removed = true;
                elf.knocked = true;
                elf.vel = Vec3::ZERO;
                elf.ang_vel = Vec3::ZERO;
            } else {
                elf.com.y = deck_y + ELF_COM_Y;
                elf.vel = Vec3::ZERO;
                elf.rot = Quat::IDENTITY;
                elf.ang_vel = Vec3::ZERO;
                elf.hit = false;
            }
        }
        self.standing_at_roll_start = self.standing_count();
    }

    pub fn drain_events(&mut self) -> Vec<SimEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn set_start_x(&mut self, x: f32) {
        if self.phase != Phase::Aiming {
            return;
        }
        self.start_x = x.clamp(-0.62, 0.62);
        self.ball.pos.x = self.start_x;
    }

    pub fn launch(&mut self, cmd: ThrowCommand) {
        if self.phase != Phase::Aiming {
            return;
        }
        self.standing_at_roll_start = self.standing_count();
        self.start_x = cmd.start_x.clamp(-0.62, 0.62);
        self.ball = Ball::from_throw(cmd);
        self.phase = Phase::Rolling;
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.on_ramp_idx = None;
        self.ski_launched = false;
        self.events.clear();
        self.boost_used = vec![false; self.hazards.len()];
    }

    pub fn knocked_count(&self) -> usize {
        self.elves.iter().filter(|e| e.knocked || e.removed).count()
    }

    pub fn standing_count(&self) -> usize {
        self.elves.len() - self.knocked_count()
    }

    pub fn knocked_this_roll(&self) -> u8 {
        self.standing_at_roll_start.saturating_sub(self.standing_count()) as u8
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;

        if self.phase == Phase::Aiming {
            return;
        }

        // Keep simulating ball & flying elves gracefully during Result too so anything sailing
        // out into the yonder keeps rolling & tumbling naturally instead of freezing mid-air!
        let emit_audio = self.phase == Phase::Rolling;
        let sub_dt = dt * 0.5;
        let oil = self.oil;
        let layout = self.layout;
        for _ in 0..2 {
            let had_impacts = self.impacts > 0;
            if let Some(ev) = step_ball_physics(
                &mut self.ball,
                sub_dt,
                had_impacts,
                oil,
                layout,
                &self.ramps,
                &self.moguls,
                &mut self.on_ramp_idx,
                &mut self.ski_launched,
            ) && emit_audio
            {
                self.events.push(ev);
            }
            if emit_audio {
                self.resolve_ball_hazards();
            }
            self.resolve_ball_elf_collisions(emit_audio);
            self.step_elves(sub_dt);
            self.resolve_elf_elf_collisions(emit_audio);
            self.resolve_elf_floor_and_walls(sub_dt, emit_audio);
        }

        if self.phase != Phase::Rolling {
            return;
        }

        self.throw_elapsed += dt;
        self.update_knocked_flags();

        // Ball is considered past the pin deck once it sails off the open back edge into the yonder
        // (or comes to rest after dropping short into the ski-jump chasm)
        let ball_done = self.ball.pos.z < self.layout.deck_end_z - 1.8 || self.ball.vel.length() < 0.30;

        // Only wait for elves still on/near the pin deck to finish wobbling or settling
        let deck_edge = self.layout.deck_end_z - 1.2;
        let max_deck_lin = self
            .elves
            .iter()
            .filter(|e| !e.removed && e.com.z > deck_edge)
            .map(|e| e.vel.length())
            .fold(0.0_f32, f32::max);
        let max_deck_ang = self
            .elves
            .iter()
            .filter(|e| !e.removed && e.com.z > deck_edge)
            .map(|e| e.ang_vel.length())
            .fold(0.0_f32, f32::max);
        let any_wobbling = self.elves.iter().any(|e| {
            if e.removed || e.knocked || !e.hit || e.com.z <= deck_edge {
                return false;
            }
            let up_y = (e.rot * Vec3::Y).y;
            up_y < 0.992 || e.ang_vel.length() > 0.45
        });

        let max_roll_time = if self.layout.is_ski_jump() {
            7.2
        } else if self.layout.is_sloped() {
            6.0
        } else {
            4.8
        };
        let calm = ball_done && max_deck_lin < 0.32 && max_deck_ang < 0.85 && !any_wobbling;
        if calm || self.throw_elapsed > max_roll_time {
            self.settle_timer += dt;
            if self.settle_timer >= 0.42 || self.throw_elapsed > max_roll_time + 0.6 {
                self.phase = Phase::Result;
            }
        } else {
            self.settle_timer = 0.0;
        }
    }

    fn resolve_ball_hazards(&mut self) {
        if self.ball.in_gutter {
            return;
        }
        let elapsed = self.elapsed;
        let layout = self.layout;
        for (idx, h) in self.hazards.iter().enumerate() {
            let hx = h.world_x(&layout, elapsed);
            let hz = h.z;

            match h.kind {
                HazardKind::TurboBoost => {
                    if self.boost_used.get(idx).copied().unwrap_or(false) {
                        continue;
                    }
                    if (self.ball.pos.x - hx).abs() < h.radius + BALL_RADIUS * 0.5
                        && (self.ball.pos.z - hz).abs() < h.half_len_z
                        && self.ball.grounded
                    {
                        if let Some(used) = self.boost_used.get_mut(idx) {
                            *used = true;
                        }
                        let horiz = Vec3::new(self.ball.vel.x, 0.0, self.ball.vel.z);
                        let dir = if horiz.length_squared() > 0.01 {
                            horiz.normalize()
                        } else {
                            Vec3::NEG_Z
                        };
                        self.ball.vel += dir * 3.8;
                        self.events.push(SimEvent::BoostPad {
                            pos: Vec3::new(hx, 0.08, hz),
                        });
                    }
                }
                HazardKind::PeppermintBumper | HazardKind::CrystalBumper => {
                    if let Some(hit_strength) =
                        collide_ball_with_bumper(&mut self.ball, hx, hz, h.radius, 0.0, 0.88, 4.8)
                    {
                        self.events.push(SimEvent::BumperHit {
                            intensity: (hit_strength / 12.0).clamp(0.25, 1.0),
                            pos: Vec3::new(hx, 0.25, hz),
                        });
                    }
                }
                HazardKind::MovingGift => {
                    let hvx = h.world_vx(elapsed);
                    if let Some(hit_strength) =
                        collide_ball_with_bumper(&mut self.ball, hx, hz, h.radius, hvx, 0.76, 3.5)
                    {
                        self.events.push(SimEvent::BumperHit {
                            intensity: (hit_strength / 12.0).clamp(0.25, 1.0),
                            pos: Vec3::new(hx, 0.25, hz),
                        });
                    }
                }
            }
        }
    }

    fn resolve_ball_elf_collisions(&mut self, emit_events: bool) {
        let ball = &mut self.ball;
        for elf in &mut self.elves {
            if elf.removed {
                continue;
            }
            let (seg_a, seg_b) = elf.capsule_segment();
            let closest = closest_point_on_segment(ball.pos, seg_a, seg_b);
            let diff = closest - ball.pos;
            let dist_sq = diff.length_squared();
            let min_dist = BALL_RADIUS + ELF_RADIUS;
            if dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
                continue;
            }

            let dist = dist_sq.sqrt();
            let normal = diff / dist;
            let penetration = min_dist - dist;

            let inv_mass_sum = BALL_INV_MASS + ELF_INV_MASS;
            ball.pos -= normal * (penetration * (BALL_INV_MASS / inv_mass_sum));
            elf.com += normal * (penetration * (ELF_INV_MASS / inv_mass_sum));

            let contact_pt = ball.pos + normal * (BALL_RADIUS - penetration * 0.5);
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
            let ang_term_ball = (r_ball.cross(normal) * BALL_INV_INERTIA).cross(r_ball).dot(normal);
            let ang_term_elf = (inv_i_elf * r_elf.cross(normal)).cross(r_elf).dot(normal);

            let restitution = 0.62;
            let denom = inv_mass_sum + ang_term_ball + ang_term_elf;
            let j_mag = -(1.0 + restitution) * vn / denom.max(1e-5);
            let j_normal = normal * j_mag;

            let tangent_vel = rel_vel - normal * vn;
            let t_speed = tangent_vel.length();
            let j_friction = if t_speed > 1e-4 {
                let t_dir = tangent_vel / t_speed;
                let t_ang_ball = (r_ball.cross(t_dir) * BALL_INV_INERTIA).cross(r_ball).dot(t_dir);
                let t_ang_elf = (inv_i_elf * r_elf.cross(t_dir)).cross(r_elf).dot(t_dir);
                let jt =
                    (-t_speed / (inv_mass_sum + t_ang_ball + t_ang_elf).max(1e-5)).clamp(-0.28 * j_mag, 0.28 * j_mag);
                t_dir * jt
            } else {
                Vec3::ZERO
            };

            let total_j = j_normal + j_friction;

            ball.vel -= total_j * BALL_INV_MASS;
            ball.ang_vel -= r_ball.cross(total_j) * BALL_INV_INERTIA * 0.45;
            elf.apply_impulse(total_j, contact_pt);

            let hit_strength = (-vn).min(16.0);
            elf.hit = true;
            self.impacts += 1;
            if emit_events && hit_strength > 0.4 {
                self.events.push(SimEvent::BallElfHit {
                    intensity: (hit_strength / 12.0).clamp(0.15, 1.0),
                    elf_id: elf.id,
                });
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
        let min_dist = ELF_RADIUS * 2.02;
        let min_dist_sq = min_dist * min_dist;

        for i in 0..n {
            if self.elves[i].removed {
                continue;
            }
            for j in (i + 1)..n {
                if self.elves[j].removed {
                    continue;
                }
                if !self.elves[i].hit && !self.elves[j].hit {
                    continue;
                }

                let (a0, a1) = self.elves[i].capsule_segment();
                let (b0, b1) = self.elves[j].capsule_segment();
                let (pa, pb) = closest_points_between_segments(a0, a1, b0, b1);

                let diff = pb - pa;
                let dist_sq = diff.length_squared();
                if dist_sq >= min_dist_sq || dist_sq < 1e-8 {
                    continue;
                }

                let dist = dist_sq.sqrt();
                let normal = diff / dist;
                let pen = (min_dist - dist) * 0.5;
                self.elves[i].com -= normal * pen;
                self.elves[j].com += normal * pen;

                let contact_pt = (pa + pb) * 0.5;
                let ri = contact_pt - self.elves[i].com;
                let rj = contact_pt - self.elves[j].com;

                let vi = self.elves[i].velocity_at(contact_pt);
                let vj = self.elves[j].velocity_at(contact_pt);
                let rel_vel = vj - vi;
                let vn = rel_vel.dot(normal);
                if vn > 0.0 {
                    continue;
                }

                let inv_ii = self.elves[i].world_inv_inertia();
                let inv_ij = self.elves[j].world_inv_inertia();
                let ang_i = (inv_ii * ri.cross(normal)).cross(ri).dot(normal);
                let ang_j = (inv_ij * rj.cross(normal)).cross(rj).dot(normal);

                let restitution = 0.68;
                let j_mag = -(1.0 + restitution) * vn / (2.0 * ELF_INV_MASS + ang_i + ang_j).max(1e-5);
                let j_normal = normal * j_mag;

                let tangent_vel = rel_vel - normal * vn;
                let t_speed = tangent_vel.length();
                let j_fric = if t_speed > 1e-4 {
                    let t_dir = tangent_vel / t_speed;
                    let ti = (inv_ii * ri.cross(t_dir)).cross(ri).dot(t_dir);
                    let tj = (inv_ij * rj.cross(t_dir)).cross(rj).dot(t_dir);
                    let jt = (-t_speed / (2.0 * ELF_INV_MASS + ti + tj).max(1e-5)).clamp(-0.22 * j_mag, 0.22 * j_mag);
                    t_dir * jt
                } else {
                    Vec3::ZERO
                };

                let total_j = j_normal + j_fric;
                self.elves[i].apply_impulse(-total_j, contact_pt);
                self.elves[j].apply_impulse(total_j, contact_pt);
                // An impulse wakes both elves, however gentle: a sleeping elf is never integrated
                // or damped, so it would hold the nudge's velocity and stall the settle check.
                self.elves[i].hit = true;
                self.elves[j].hit = true;

                let impact_speed = (-vn).min(12.0);
                if impact_speed > 0.35 {
                    self.impacts += 1;
                    if emit_events {
                        self.events.push(SimEvent::ElfElfHit {
                            intensity: (impact_speed / 10.0).clamp(0.12, 0.9),
                        });
                    }
                }
            }
        }
    }

    fn resolve_elf_floor_and_walls(&mut self, dt: f32, emit_events: bool) {
        const BASE_R: f32 = 0.088;
        const BASE_Y: f32 = -ELF_COM_Y;
        const CONTACTS: [(Vec3, f32); 6] = [
            (Vec3::new(BASE_R, BASE_Y, 0.0), 0.0),
            (Vec3::new(-BASE_R, BASE_Y, 0.0), 0.0),
            (Vec3::new(0.0, BASE_Y, BASE_R), 0.0),
            (Vec3::new(0.0, BASE_Y, -BASE_R), 0.0),
            (Vec3::new(0.0, 0.34 - ELF_COM_Y, 0.0), 0.128),
            (Vec3::new(0.0, 0.56 - ELF_COM_Y, 0.0), 0.105),
        ];

        let layout = self.layout;
        let kickback_e = self.oil.kickback_restitution;

        for elf in &mut self.elves {
            if elf.removed || (!elf.hit && !elf.knocked) {
                continue;
            }

            let floor_y = floor_height_at(elf.com.x, elf.com.z, &layout);
            let in_yonder = elf.com.z < layout.deck_end_z;
            let mut grounded_contacts = 0u32;

            for &(local_off, radius) in &CONTACTS {
                let world_pt = elf.com + elf.rot * local_off;
                let contact_bottom_y = world_pt.y - radius;
                let pen = floor_y - contact_bottom_y;
                if pen <= 0.0 {
                    continue;
                }
                grounded_contacts += 1;

                elf.com.y += pen * 0.72;
                let contact_pt = Vec3::new(world_pt.x, floor_y, world_pt.z);
                let r = contact_pt - elf.com;

                let v_pt = elf.velocity_at(contact_pt);
                let vn = v_pt.y;
                if vn < 0.0 {
                    let inv_i = elf.world_inv_inertia();
                    let ang_term = (inv_i * r.cross(Vec3::Y)).cross(r).y;
                    let restitution = if vn < -1.4 {
                        if in_yonder { 0.30 } else { 0.24 }
                    } else {
                        0.0
                    };
                    let jn = -(1.0 + restitution) * vn / (ELF_INV_MASS + ang_term).max(1e-5);
                    elf.apply_impulse(Vec3::new(0.0, jn, 0.0), contact_pt);

                    let v_horiz = Vec3::new(v_pt.x, 0.0, v_pt.z);
                    let h_speed = v_horiz.length();
                    if h_speed > 1e-4 {
                        let t_dir = v_horiz / h_speed;
                        let t_ang = (inv_i * r.cross(t_dir)).cross(r).dot(t_dir);
                        let mu = if in_yonder { 0.42 } else { 0.28 };
                        let jt = (-h_speed / (ELF_INV_MASS + t_ang).max(1e-5)).clamp(-mu * jn, mu * jn);
                        elf.apply_impulse(t_dir * jt, contact_pt);
                    }
                }
            }

            if grounded_contacts > 0 {
                let lin_damp = (1.0 - (if in_yonder { 1.15 } else { 1.35 }) * dt).max(0.0);
                let ang_damp = (1.0 - 2.1 * dt).max(0.0);
                elf.vel.x *= lin_damp;
                elf.vel.z *= lin_damp;
                elf.ang_vel *= ang_damp;

                let up_y = (elf.rot * Vec3::Y).y;
                if up_y > 0.985 && elf.vel.length() < 0.08 && elf.ang_vel.length() < 0.35 {
                    elf.vel = Vec3::ZERO;
                    elf.ang_vel *= (1.0 - 10.0 * dt).max(0.0);
                }
            }

            // Side kickbacks only along the alley/pin-deck; once past deck_end_z elves fly freely into the yonder!
            if !in_yonder {
                let cx = layout.center_x(elf.com.z);
                let local_x = elf.com.x - cx;
                let wall_x = PIT_HALF_WIDTH - ELF_RADIUS * 1.15;
                if local_x.abs() > wall_x {
                    let sign = local_x.signum();
                    elf.com.x = cx + sign * wall_x;
                    let impact = elf.vel.x * sign;
                    if impact > 0.0 {
                        elf.vel.x = -elf.vel.x * kickback_e;
                        elf.vel.z *= 0.88;
                        elf.ang_vel *= 0.85;
                        if emit_events && impact > 1.2 {
                            self.events.push(SimEvent::KickbackHit {
                                intensity: (impact / 10.0).clamp(0.15, 0.9),
                            });
                        }
                    }
                }
            }
        }
    }

    fn update_knocked_flags(&mut self) {
        let layout = self.layout;
        for elf in &mut self.elves {
            if elf.knocked || elf.removed {
                continue;
            }
            let up_y = (elf.rot * Vec3::Y).y;
            let cx = layout.center_x(elf.com.z);
            let off_deck = (elf.com.x - cx).abs() > LANE_HALF_WIDTH + 0.05 || elf.com.z < layout.deck_end_z + 0.05;
            if up_y < 0.57 || off_deck {
                elf.knocked = true;
            }
        }
    }

    /// Predict the curved trajectory preview using the default pine-lodge profile.
    pub fn predict_preview_points(cmd: ThrowCommand, count: usize) -> Vec<Vec3> {
        Self::predict_preview_points_for_alley(cmd, count, OilProfile::default(), LaneLayout::default(), &[], &[], &[])
    }

    /// Predict 3D trajectory points using exact Skid -> Hook -> Roll physics, curves, ramps,
    /// downhill mogul domes, and Olympic ski-jump flight arcs!
    pub fn predict_preview_points_for_alley(
        cmd: ThrowCommand,
        count: usize,
        oil: OilProfile,
        layout: LaneLayout,
        hazards: &[LaneHazard],
        ramps: &[LaneRamp],
        moguls: &[MogulBump],
    ) -> Vec<Vec3> {
        let mut ball = Ball::from_throw(cmd);
        let mut boost_used = vec![false; hazards.len()];
        let mut on_ramp = None;
        let mut ski_launched = false;
        let dt = 1.0 / 120.0;
        let mut pts = Vec::with_capacity(count);
        let mut step_counter = 0;

        let max_steps = if layout.is_ski_jump() {
            760
        } else if layout.is_sloped() {
            640
        } else {
            520
        };
        let stride = if layout.is_ski_jump() {
            10
        } else if layout.is_sloped() {
            9
        } else {
            8
        };
        let min_y = layout.yonder_floor_y() + 0.05;

        while pts.len() < count && step_counter < max_steps {
            let _ = step_ball_physics(
                &mut ball,
                dt,
                false,
                oil,
                layout,
                ramps,
                moguls,
                &mut on_ramp,
                &mut ski_launched,
            );
            if !ball.in_gutter {
                for (i, h) in hazards.iter().enumerate() {
                    let hx = layout.center_x(h.z) + h.offset_x;
                    match h.kind {
                        HazardKind::PeppermintBumper | HazardKind::CrystalBumper => {
                            let _ = collide_ball_with_bumper(&mut ball, hx, h.z, h.radius, 0.0, 0.88, 4.8);
                        }
                        HazardKind::TurboBoost
                            if !boost_used[i]
                                && (ball.pos.x - hx).abs() < h.radius + BALL_RADIUS * 0.5
                                && (ball.pos.z - h.z).abs() < h.half_len_z
                                && ball.grounded =>
                        {
                            boost_used[i] = true;
                            let dir = Vec3::new(ball.vel.x, 0.0, ball.vel.z).normalize_or_zero();
                            ball.vel += dir * 3.8;
                        }
                        _ => {}
                    }
                }
            }
            step_counter += 1;

            if ball.pos.z < layout.head_pin_z + 0.35 || ball.in_gutter {
                break;
            }
            // Stop preview if a weak ski jump already dropped onto the deep chasm floor
            if layout.is_ski_jump() && ball.pos.y <= layout.yonder_floor_y() + BALL_RADIUS + 0.05 && ball.grounded {
                break;
            }
            if step_counter % stride == 0 {
                let y = (ball.pos.y - BALL_RADIUS + 0.055).max(min_y);
                pts.push(Vec3::new(ball.pos.x, y, ball.pos.z));
            }
        }
        pts
    }
}

fn collide_ball_with_bumper(
    ball: &mut Ball,
    hx: f32,
    hz: f32,
    radius: f32,
    hvx: f32,
    restitution: f32,
    min_rebound_speed: f32,
) -> Option<f32> {
    // Allow an airborne ramp-launched ball to fly cleanly OVER bumpers!
    if ball.pos.y - BALL_RADIUS > 0.28 {
        return None;
    }

    let diff = Vec3::new(ball.pos.x - hx, 0.0, ball.pos.z - hz);
    let dist_sq = diff.length_squared();
    let min_dist = BALL_RADIUS + radius;
    if dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
        return None;
    }

    let dist = dist_sq.sqrt();
    let normal = diff / dist;
    let pen = min_dist - dist;
    ball.pos.x += normal.x * pen;
    ball.pos.z += normal.z * pen;

    let rel_vel = Vec3::new(ball.vel.x - hvx, 0.0, ball.vel.z);
    let vn = rel_vel.dot(normal);
    if vn >= 0.0 {
        return None;
    }

    let rebound = (-(1.0 + restitution) * vn).max(min_rebound_speed);
    ball.vel.x += normal.x * rebound;
    ball.vel.z += normal.z * rebound;
    // Keep ball moving down the alley if it hits a bumper near head-on so it doesn't stall
    if ball.vel.z > -1.8 {
        ball.vel.z = ball.vel.z.min(-2.2);
    }
    Some((-vn).max(2.0))
}

fn floor_height_at(x: f32, z: f32, layout: &LaneLayout) -> f32 {
    if z < layout.deck_end_z {
        return layout.yonder_floor_y(); // Open snowy valley beyond the back of the deck!
    }
    if let Some(by) = layout.base_y(z) {
        let local_x = x - layout.center_x(z);
        if local_x.abs() > PIT_HALF_WIDTH && layout.is_ski_jump() {
            layout.yonder_floor_y()
        } else if local_x.abs() > LANE_HALF_WIDTH + 0.02 {
            by - 0.055 // Gutter trough
        } else {
            by // Lane / pin deck surface
        }
    } else {
        layout.yonder_floor_y() // Open-air ski-jump chasm floor!
    }
}

/// Pure Skid -> Hook -> Roll rigid-body step for the bowling ball with curved-lane gutters,
/// 3D launch ramps, downhill mogul heightfields, Olympic ski-jump flight, and open back!
#[allow(clippy::too_many_arguments)]
fn step_ball_physics(
    ball: &mut Ball,
    dt: f32,
    had_impacts: bool,
    oil: OilProfile,
    layout: LaneLayout,
    ramps: &[LaneRamp],
    moguls: &[MogulBump],
    on_ramp: &mut Option<usize>,
    ski_launched: &mut bool,
) -> Option<SimEvent> {
    let mut emitted = None;
    let prev_z = ball.pos.z;
    let past_deck = ball.pos.z < layout.deck_end_z;
    let sloped_terrain = layout.is_sloped() || !moguls.is_empty();

    if !ball.in_gutter || past_deck {
        // Once past the end of the gutter, ball launches freely out into the snowy yonder!
        if past_deck && ball.in_gutter {
            ball.in_gutter = false;
            ball.grounded = false;
        }

        if (!ball.grounded || sloped_terrain) && on_ramp.is_none() {
            ball.vel.y -= GRAVITY * dt;
        }

        ball.pos += ball.vel * dt;

        // Check 3D wedge launch ramps along the lane surface (Candy Ramps)
        let mut ramp_hit: Option<(usize, f32, f32)> = None;
        if !past_deck {
            for (idx, r) in ramps.iter().enumerate() {
                if let Some((ry, slope)) = r.sample(&layout, ball.pos.x, ball.pos.z) {
                    let base = layout.base_y(ball.pos.z).unwrap_or(0.0);
                    ramp_hit = Some((idx, base + ry, slope));
                    break;
                }
            }
        }

        let mut riding_ramp = false;
        if let Some((idx, ramp_y, slope)) = ramp_hit {
            let ramp_center_y = ramp_y + BALL_RADIUS;
            if ball.pos.y <= ramp_center_y + 0.045 {
                ball.pos.y = ramp_center_y;
                ball.vel.y = (-ball.vel.z).max(0.0) * slope;
                ball.grounded = true;
                *on_ramp = Some(idx);
                riding_ramp = true;

                // Keep forward speed crisp on the ramp while preserving side-hook spin
                let ramp_drag = (1.0 - 0.03 * dt).max(0.0);
                ball.vel.x *= ramp_drag;
                ball.vel.z *= ramp_drag;
                ball.ang_vel.x = ball.vel.z / BALL_RADIUS;
            }
        } else if let Some(prev_idx) = *on_ramp {
            *on_ramp = None;
            ball.grounded = false;
            if let Some(ramp) = ramps.get(prev_idx)
                && ball.pos.z <= ramp.z_end + 0.08
                && ball.vel.z < -1.0
            {
                let launch_vy = ((-ball.vel.z) * ramp.slope()).max(1.45);
                ball.vel.y = ball.vel.y.max(launch_vy);
                emitted = Some(SimEvent::RampLaunch { pos: ball.pos });
            }
        }

        // Detect crossing the Ski Jump takeoff lip into the open-air chasm!
        if let Some(lip_z) = layout.ski_jump_lip_z()
            && !*ski_launched
            && prev_z >= lip_z
            && ball.pos.z < lip_z
        {
            *ski_launched = true;
            ball.grounded = false;
            let lip_slope = (-layout.base_dy_dz(lip_z + 0.02)).max(0.25);
            let launch_vy = ((-ball.vel.z) * lip_slope).max(1.8);
            ball.vel.y = ball.vel.y.max(launch_vy);
            emitted = Some(SimEvent::RampLaunch { pos: ball.pos });
        }

        let mut on_yonder = past_deck;
        let mut active_surface_y = layout.yonder_floor_y();

        if !riding_ramp {
            let local_x = ball.pos.x - layout.center_x(ball.pos.z);
            let (surface_y, normal, is_yonder) = if past_deck {
                (layout.yonder_floor_y(), Vec3::Y, true)
            } else if let Some((sy, dy_dx, dy_dz)) = layout.sample_surface(ball.pos.x, ball.pos.z, moguls) {
                // On the Ski Jump, if a short jump already dropped below the elevated landing deck
                // or flew wide past the landing deck rails, it stays on the deep snowy valley floor!
                let under_deck =
                    layout.is_ski_jump() && (ball.pos.y + BALL_RADIUS < sy - 0.25 || local_x.abs() > PIT_HALF_WIDTH);
                if under_deck {
                    (layout.yonder_floor_y(), Vec3::Y, true)
                } else {
                    (sy, Vec3::new(-dy_dx, 1.0, -dy_dz).normalize(), false)
                }
            } else {
                // Open-air chasm under the Ski Jump!
                (layout.yonder_floor_y(), Vec3::Y, true)
            };

            on_yonder = is_yonder;
            active_surface_y = surface_y;
            let ground_center_y = surface_y + BALL_RADIUS;

            if ball.pos.y <= ground_center_y {
                ball.pos.y = ground_center_y;
                let vn = ball.vel.dot(normal);
                if vn < 0.0 {
                    let impact = -vn;
                    if !ball.grounded && impact > 0.85 && !is_yonder {
                        emitted = Some(SimEvent::BallLanded {
                            intensity: (impact / 4.2).clamp(0.2, 0.95),
                        });
                    }
                    if impact > 1.35 {
                        let bounce = if is_yonder { 0.24 } else { 0.16 };
                        ball.vel -= (1.0 + bounce) * vn * normal;
                        ball.grounded = false;
                    } else {
                        // Project velocity cleanly onto the 3D sloped/mogul tangent plane!
                        ball.vel -= vn * normal;
                        ball.grounded = true;
                    }
                } else if vn > 0.40 {
                    // Cresting a mogul bump or lip at speed launches the ball airborne!
                    ball.grounded = false;
                }

                if is_yonder {
                    // Deep snow drag in the valley / chasm (slightly thicker in chasm so short falls settle briskly)
                    let drag_rate = if past_deck { 0.52 } else { 1.15 };
                    let snow_drag = (1.0 - drag_rate * dt).max(0.0);
                    ball.vel.x *= snow_drag;
                    ball.vel.z *= snow_drag;
                    ball.ang_vel.x = ball.vel.z / BALL_RADIUS;
                    ball.ang_vel.z = -ball.vel.x / BALL_RADIUS;
                    ball.ang_vel.y *= (1.0 - 1.2 * dt).max(0.0);
                } else {
                    // Coulomb contact-point friction: Skid (oil) -> Hook (dry backend) -> Pure Roll!
                    let r_contact = -normal * BALL_RADIUS;
                    let v_contact = ball.vel + ball.ang_vel.cross(r_contact);
                    let v_slip = v_contact - normal * v_contact.dot(normal);
                    let slip_speed = v_slip.length();

                    let dry_t = ((oil.oil_end_z - ball.pos.z) / oil.transition_len.max(0.2)).clamp(0.0, 1.0);
                    let mu = oil.mu_oil + dry_t * (oil.mu_dry - oil.mu_oil);

                    if slip_speed > 0.04 {
                        let normal_force = BALL_MASS * GRAVITY * normal.y.max(0.35);
                        let max_j = mu * normal_force * dt;
                        let stop_slip_j = slip_speed / (BALL_INV_MASS + BALL_RADIUS * BALL_RADIUS * BALL_INV_INERTIA);
                        let j_mag = max_j.min(stop_slip_j);
                        let j_fric = -(v_slip / slip_speed) * j_mag;

                        ball.vel += j_fric * BALL_INV_MASS;
                        ball.ang_vel += r_contact.cross(j_fric) * BALL_INV_INERTIA;
                    } else {
                        let roll_drag = (1.0 - oil.roll_drag * dt).max(0.0);
                        ball.vel.x *= roll_drag;
                        ball.vel.z *= roll_drag;
                        ball.ang_vel.x = ball.vel.z / BALL_RADIUS;
                        ball.ang_vel.z = -ball.vel.x / BALL_RADIUS;
                    }

                    ball.ang_vel.y *= (1.0 - 0.45 * dt).max(0.0);
                }
            } else if sloped_terrain {
                // Ball is above the surface (e.g., airborne off a mogul crest or soaring over the Ski Jump chasm!)
                ball.grounded = false;
            }
        }

        // Check lane gutter entry before reaching the pin rack (only when on a solid lane section & near surface height)
        if !on_yonder {
            let local_x = ball.pos.x - layout.center_x(ball.pos.z);
            if !had_impacts
                && ball.pos.y < active_surface_y + BALL_RADIUS + 0.14
                && local_x.abs() > LANE_HALF_WIDTH + 0.035
                && ball.pos.z > layout.head_pin_z + 0.45
            {
                ball.in_gutter = true;
                ball.gutter_side = local_x.signum();
                ball.vel.x = 0.0;
                ball.ang_vel.z = 0.0;
                ball.ang_vel.y = 0.0;
                *on_ramp = None;
                emitted = Some(SimEvent::GutterEntered);
            } else if local_x.abs() > PIT_HALF_WIDTH - BALL_RADIUS {
                // Keep deflected pin-deck balls inside the deck side rails until they exit the open back
                ball.pos.x = layout.center_x(ball.pos.z) + local_x.signum() * (PIT_HALF_WIDTH - BALL_RADIUS);
                ball.vel.x *= -0.35;
            }
        }
    } else {
        // Gutter channel physics: follows curved centerlines AND downhill slopes; exits freely over ski-jump gaps!
        if let Some(base_y) = layout.base_y(ball.pos.z) {
            let target_x = layout.center_x(ball.pos.z) + ball.gutter_side * GUTTER_CENTER_X;
            let target_y = base_y + BALL_RADIUS - 0.06;
            ball.pos.x += (target_x - ball.pos.x) * (16.0 * dt).min(1.0);
            ball.pos.y += (target_y - ball.pos.y) * (16.0 * dt).min(1.0);
            ball.vel.x = layout.slope_dx_dz(ball.pos.z) * ball.vel.z;
            ball.vel.y = 0.0;
            // Downhill gravity helps gutter balls keep rolling down mountain slopes
            let slope_z = layout.base_dy_dz(ball.pos.z);
            ball.vel.z -= GRAVITY * slope_z * 0.50 * dt;
            ball.vel.z *= (1.0 - 0.14 * dt).max(0.0);
            ball.pos.z += ball.vel.z * dt;
            ball.ang_vel = Vec3::new(ball.vel.z / BALL_RADIUS, 0.0, 0.0);
        } else {
            // Ran off the end of the ski-jump inrun gutter into open air!
            ball.in_gutter = false;
            ball.grounded = false;
        }
    }

    let omega_len = ball.ang_vel.length();
    if omega_len > 1e-4 {
        let dq = Quat::from_axis_angle(ball.ang_vel / omega_len, omega_len * dt);
        ball.rot = (dq * ball.rot).normalize();
    }

    emitted
}

fn closest_point_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let denom = ab.length_squared();
    if denom < 1e-8 {
        return a;
    }
    let t = (p - a).dot(ab) / denom;
    a + ab * t.clamp(0.0, 1.0)
}

fn closest_points_between_segments(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);

    let (s, t) = if a <= 1e-8 && e <= 1e-8 {
        (0.0, 0.0)
    } else if a <= 1e-8 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-8 {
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

    fn run_throw_on(alley: AlleyId, seed: u64, cmd: ThrowCommand) -> BowlingSim {
        let mut sim = BowlingSim::new(seed);
        sim.set_alley(alley);
        sim.launch(cmd);
        let dt = 1.0 / 120.0;
        for _ in 0..960 {
            sim.step(dt);
            if sim.phase == Phase::Result {
                break;
            }
        }
        sim
    }

    #[test]
    fn rack_starts_with_ten_standing_elves_inside_lane() {
        let sim = BowlingSim::new(42);
        assert_eq!(sim.elves.len(), 10);
        assert_eq!(sim.standing_count(), 10);
        for elf in &sim.elves {
            assert!(elf.com.x.abs() + ELF_RADIUS < LANE_HALF_WIDTH);
            assert!((elf.boots_pos().y).abs() < 1e-5);
        }
    }

    #[test]
    fn variable_lane_lengths_place_head_pin_at_alley_z() {
        let mut sim = BowlingSim::new(1);
        sim.set_alley(AlleyId::SantasWorkshop);
        let short_z = sim.elves[0].com.z;
        sim.set_alley(AlleyId::GlacierCavern);
        let long_z = sim.elves[0].com.z;
        assert!(
            short_z > HEAD_PIN_Z && long_z < HEAD_PIN_Z,
            "expected short workshop ({short_z}) closer than classic and long glacier ({long_z}) farther"
        );
    }

    #[test]
    fn strong_pocket_throw_scatters_elves_and_ball_flies_into_yonder() {
        let sim = run_throw_on(
            AlleyId::PineLodge,
            7,
            ThrowCommand {
                start_x: 0.22,
                power: 0.92,
                aim_angle: 0.015,
                spin: -0.45,
            },
        );
        assert_eq!(sim.phase, Phase::Result);
        assert!(!sim.ball.in_gutter);
        assert!(
            sim.knocked_count() >= 7,
            "expected strong throw to knock at least 7 elves, got {}",
            sim.knocked_count()
        );
        assert!(
            sim.ball.pos.z < sim.layout.deck_end_z - 1.5,
            "ball should sail freely past the open back into the yonder: z={}",
            sim.ball.pos.z
        );
    }

    #[test]
    fn glacier_single_curve_sweeps_left_and_rewards_left_spin() {
        let layout = AlleyId::GlacierCavern.layout();
        assert!(layout.center_x(0.0).abs() < 1e-5);
        assert!(
            layout.pin_deck_x() < -1.0,
            "glacier curve should sweep monotonically left to offset deck"
        );
        // Verify monotonic leftward curve (no double S-bend!)
        let mut prev_x = layout.center_x(0.0);
        for i in 1..=20 {
            let z = (i as f32 / 20.0) * layout.head_pin_z;
            let cx = layout.center_x(z);
            assert!(
                cx <= prev_x + 1e-4,
                "expected single monotonic leftward curve, got x={cx} after {prev_x} at z={z}"
            );
            prev_x = cx;
        }

        // Dead straight shot from the right side misses the leftward sweep and drops into the right gutter
        let straight_miss = run_throw_on(
            AlleyId::GlacierCavern,
            7,
            ThrowCommand {
                start_x: 0.35,
                power: 0.78,
                aim_angle: 0.0,
                spin: 0.0,
            },
        );
        assert_eq!(straight_miss.knocked_count(), 0);

        // Straight aim + big left-hook spin curves smoothly around the single bend into the offset elf rack!
        let hooked = run_throw_on(
            AlleyId::GlacierCavern,
            7,
            ThrowCommand {
                start_x: 0.12,
                power: 0.78,
                aim_angle: 0.0,
                spin: -0.82,
            },
        );
        assert!(
            !hooked.ball.in_gutter && hooked.knocked_count() >= 5,
            "expected big left-hook spin to curve into the Glacier elf rack (deck_x={}), got knocked={} gutter={} ball_pos={:?}",
            layout.pin_deck_x(),
            hooked.knocked_count(),
            hooked.ball.in_gutter,
            hooked.ball.pos
        );
    }

    #[test]
    fn candy_ramp_launches_ball_airborne_over_bumper() {
        let mut sim = BowlingSim::new(11);
        sim.set_alley(AlleyId::CandyRamps);
        sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.85,
            aim_angle: 0.0,
            spin: 0.0,
        });

        let mut saw_launch = false;
        let mut saw_bumper = false;
        let mut max_y = 0.0_f32;
        let dt = 1.0 / 120.0;
        for _ in 0..480 {
            sim.step(dt);
            max_y = max_y.max(sim.ball.pos.y);
            for ev in sim.drain_events() {
                match ev {
                    SimEvent::RampLaunch { .. } => saw_launch = true,
                    SimEvent::BumperHit { .. } => saw_bumper = true,
                    _ => {}
                }
            }
            if sim.phase == Phase::Result {
                break;
            }
        }

        assert!(saw_launch, "expected center ramp to emit SimEvent::RampLaunch");
        assert!(
            !saw_bumper,
            "expected airborne ramp launch to cleanly clear the peppermint bumper behind the ramp"
        );
        assert!(
            max_y > BALL_RADIUS + 0.42,
            "expected ball to catch significant air off the launch ramp, got max_y={max_y}"
        );
        assert!(
            sim.knocked_count() >= 6,
            "expected center launch jump to land and smash the elf rack, got {}",
            sim.knocked_count()
        );
    }

    #[test]
    fn bumper_hazard_deflects_ball_and_emits_event() {
        let mut sim = BowlingSim::new(5);
        sim.set_alley(AlleyId::SantasWorkshop);
        // Shoot straight at the left peppermint bumper at x = -0.54, z = -3.6
        sim.launch(ThrowCommand {
            start_x: -0.54,
            power: 0.85,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let mut saw_bumper = false;
        let dt = 1.0 / 120.0;
        for _ in 0..200 {
            sim.step(dt);
            for ev in sim.drain_events() {
                if matches!(ev, SimEvent::BumperHit { .. }) {
                    saw_bumper = true;
                }
            }
        }
        assert!(
            saw_bumper,
            "expected ball aimed at peppermint bumper to trigger BumperHit"
        );
    }

    #[test]
    fn skid_hook_roll_curves_late_in_dry_backend() {
        let left_hook = BowlingSim::predict_preview_points(
            ThrowCommand {
                start_x: 0.0,
                power: 0.72,
                aim_angle: 0.0,
                spin: -0.85,
            },
            16,
        );
        let mid_left = left_hook[left_hook.len() / 2].x;
        let end_left = left_hook.last().unwrap().x;
        assert!(end_left < -0.18);
        assert!((end_left - mid_left).abs() > mid_left.abs());
    }

    #[test]
    fn spare_sweep_removes_knocked_and_keeps_standing_elves() {
        let mut sim = run_throw_on(
            AlleyId::PineLodge,
            7,
            ThrowCommand {
                start_x: -0.60,
                power: 0.35,
                aim_angle: 0.0,
                spin: 0.0,
            },
        );
        let knocked_r1 = sim.knocked_this_roll() as usize;
        assert!(knocked_r1 > 0 && knocked_r1 < 10);
        let remaining_before = sim.standing_count();

        sim.prepare_next_roll(false);
        assert_eq!(sim.phase, Phase::Aiming);
        assert_eq!(sim.standing_count(), remaining_before);
        assert_eq!(sim.elves.iter().filter(|e| e.removed).count(), knocked_r1);
    }

    #[test]
    fn gentle_tilt_recovers_via_boot_base_support() {
        let mut sim = BowlingSim::new(99);
        sim.phase = Phase::Rolling;
        sim.ball.pos.z = -30.0;
        sim.ball.vel = Vec3::ZERO;
        let head = &mut sim.elves[0];
        head.hit = true;
        head.rot = Quat::from_rotation_z(0.16);

        let dt = 1.0 / 120.0;
        for _ in 0..360 {
            sim.step(dt);
        }
        assert!(!sim.elves[0].knocked);
    }

    #[test]
    fn alley_oil_profiles_produce_distinct_hook_timings() {
        let cmd = ThrowCommand {
            start_x: 0.0,
            power: 0.72,
            aim_angle: 0.0,
            spin: -0.85,
        };
        let straight = LaneLayout::default();
        let ice = BowlingSim::predict_preview_points_for_alley(
            cmd,
            16,
            AlleyId::GlacierCavern.oil_profile(),
            straight,
            &[],
            &[],
            &[],
        );
        let oak = BowlingSim::predict_preview_points_for_alley(
            cmd,
            16,
            AlleyId::SantasWorkshop.oil_profile(),
            straight,
            &[],
            &[],
            &[],
        );
        let mid_ice = ice[ice.len() / 2].x.abs();
        let mid_oak = oak[oak.len() / 2].x.abs();
        assert!(mid_oak > mid_ice * 1.35);
    }

    #[test]
    fn alpine_moguls_accelerates_downhill_and_reaches_lower_elf_deck() {
        let mut sim = BowlingSim::new(21);
        sim.set_alley(AlleyId::AlpineMoguls);
        let deck_y = sim.layout.deck_y();
        assert!(deck_y < -2.0, "alpine moguls deck should sit far downhill");
        for elf in &sim.elves {
            assert!((elf.boots_pos().y - deck_y).abs() < 1e-4);
        }

        let cmd = ThrowCommand {
            start_x: 0.05,
            power: 0.55,
            aim_angle: 0.0,
            spin: 0.0,
        };
        let start_speed = 6.8 + cmd.power * 7.6;
        sim.launch(cmd);

        let mut max_speed = 0.0_f32;
        let dt = 1.0 / 120.0;
        for _ in 0..960 {
            sim.step(dt);
            max_speed = max_speed.max(sim.ball.vel.length());
            if sim.phase == Phase::Result {
                break;
            }
        }
        assert!(
            max_speed > start_speed + 1.5,
            "expected downhill slope to accelerate ball beyond launch speed ({start_speed}), got max_speed={max_speed}"
        );
        assert!(
            sim.knocked_count() >= 4,
            "expected downhill mogul run to reach and knock elves at the bottom, got knocked={} pos={:?}",
            sim.knocked_count(),
            sim.ball.pos
        );
    }

    #[test]
    fn ski_jump_launches_across_chasm_and_rewards_power_control() {
        // 1. Weak throw launches off lip but falls short into the snowy pine chasm
        let mut short_sim = BowlingSim::new(33);
        short_sim.set_alley(AlleyId::SkiJump);
        short_sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.0,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let mut short_launched = false;
        let dt = 1.0 / 120.0;
        for _ in 0..1100 {
            short_sim.step(dt);
            for ev in short_sim.drain_events() {
                if matches!(ev, SimEvent::RampLaunch { .. }) {
                    short_launched = true;
                }
            }
            if short_sim.phase == Phase::Result {
                break;
            }
        }
        assert!(short_launched, "expected even soft ski jump to trigger lip RampLaunch");
        assert_eq!(
            short_sim.knocked_count(),
            0,
            "expected 0% power ski jump to drop short into the chasm, pos={:?}",
            short_sim.ball.pos
        );

        // 2. Strong jump soars across the 7.8m open chasm and smashes the lower elf stadium!
        let mut big_sim = BowlingSim::new(33);
        big_sim.set_alley(AlleyId::SkiJump);
        big_sim.launch(ThrowCommand {
            start_x: 0.0,
            power: 0.68,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let mut saw_launch = false;
        let mut saw_chasm_flight = false;
        for _ in 0..1100 {
            big_sim.step(dt);
            if big_sim.layout.base_y(big_sim.ball.pos.z).is_none()
                && big_sim.ball.pos.y > big_sim.layout.yonder_floor_y() + 1.5
            {
                saw_chasm_flight = true;
            }
            for ev in big_sim.drain_events() {
                if matches!(ev, SimEvent::RampLaunch { .. }) {
                    saw_launch = true;
                }
            }
            if big_sim.phase == Phase::Result {
                break;
            }
        }
        assert!(saw_launch, "expected ski jump takeoff lip to emit RampLaunch");
        assert!(saw_chasm_flight, "expected ball to soar high over the open-air chasm");
        assert!(
            big_sim.knocked_count() >= 6,
            "expected strong ski jump to clear the chasm and smash the elf rack, got knocked={} pos={:?}",
            big_sim.knocked_count(),
            big_sim.ball.pos
        );
    }

    #[test]
    fn nudged_sleeping_elf_wakes_so_the_roll_can_settle() {
        // An elf that has never been hit is "asleep": `step_elves` does not integrate or damp it.
        // A slow elf-on-elf nudge used to hand it an impulse without waking it, so it kept that
        // velocity forever and the settle check waited out the whole hard roll timeout on it.
        let mut sim = BowlingSim::new(7);
        sim.set_alley(AlleyId::PineLodge);
        sim.launch(ThrowCommand {
            start_x: -0.42,
            power: 0.805,
            aim_angle: 0.0,
            spin: 0.0,
        });
        let dt = 1.0 / 120.0;
        for step in 0..960 {
            sim.step(dt);
            for elf in &sim.elves {
                assert!(
                    elf.hit || elf.knocked || (elf.vel == Vec3::ZERO && elf.ang_vel == Vec3::ZERO),
                    "sleeping elf {} carries velocity {:?} / spin {:?} at step {step} that is never integrated",
                    elf.id,
                    elf.vel,
                    elf.ang_vel
                );
            }
            if sim.phase == Phase::Result {
                break;
            }
        }
        assert_eq!(sim.phase, Phase::Result);
        assert!(
            sim.throw_elapsed < 4.8,
            "the rack was at rest, yet the roll ran to the hard timeout ({}s)",
            sim.throw_elapsed
        );
    }

    #[test]
    fn ski_jump_preview_reaches_across_chasm_to_landing_hill() {
        let alley = AlleyId::SkiJump;
        let pts = BowlingSim::predict_preview_points_for_alley(
            ThrowCommand {
                start_x: 0.0,
                power: 0.70,
                aim_angle: 0.0,
                spin: 0.0,
            },
            30,
            alley.oil_profile(),
            alley.layout(),
            &alley.hazards(),
            &alley.ramps(),
            &alley.moguls(),
        );
        let last = pts.last().copied().unwrap_or(Vec3::ZERO);
        assert!(
            pts.len() >= 15 && last.z < -18.0,
            "expected Ski Jump preview arc to soar across the 7.8m chasm onto the landing hill, got {} pts, last={last:?}",
            pts.len()
        );
    }
}
