use engine::sim::Rng;
use glam::{Mat3, Mat4, Quat, Vec3};

use crate::levels::OilProfile;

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
// Solid sphere inertia I = 2/5 m r^2
pub const BALL_INERTIA: f32 = 0.4 * BALL_MASS * BALL_RADIUS * BALL_RADIUS;
pub const BALL_INV_INERTIA: f32 = 1.0 / BALL_INERTIA;

pub const ELF_RADIUS: f32 = 0.132;
pub const ELF_HEIGHT: f32 = 0.68;
/// Height of center of mass above boots (slightly bottom-weighted like a real bowling pin).
pub const ELF_COM_Y: f32 = 0.255;
pub const ELF_MASS: f32 = 1.55; // ~3.4 lb bowling pin
pub const ELF_INV_MASS: f32 = 1.0 / ELF_MASS;
// Principal moments of inertia around COM for a tapered bottom-weighted elf-pin
const ELF_I_XZ: f32 = 0.052;
const ELF_I_Y: f32 = 0.016;
const ELF_INV_INERTIA_LOCAL: Vec3 = Vec3::new(1.0 / ELF_I_XZ, 1.0 / ELF_I_Y, 1.0 / ELF_I_XZ);

/// Capsule spine endpoints in elf-local space (relative to boots at y=0).
const ELF_SEG_A_Y: f32 = 0.135;
const ELF_SEG_B_Y: f32 = 0.54;

pub const PIN_DX: f32 = 0.44;
pub const PIN_DZ: f32 = 0.39;

const GRAVITY: f32 = 9.81 * 1.18; // Crisp scale-matched gravity (~11.58 m/s^2)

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
    GutterEntered,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThrowCommand {
    /// Lateral start position across the lane (`-0.62..0.62`).
    pub start_x: f32,
    /// Normalized throw power (`0.0..1.0`).
    pub power: f32,
    /// Horizontal aim angle in radians (negative = left, positive = right).
    pub aim_angle: f32,
    /// Normalized lateral hook spin (`-1.0..1.0`, negative = hook left, positive = hook right).
    pub spin: f32,
}

#[derive(Clone, Debug)]
pub struct Ball {
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    /// True 3D physical angular velocity (rad/s) driving Skid -> Hook -> Roll friction.
    pub ang_vel: Vec3,
    pub in_gutter: bool,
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
            launched: false,
            grounded: true,
        }
    }

    fn from_throw(cmd: ThrowCommand) -> Self {
        let mut ball = Self::at_start(cmd.start_x);
        let power = cmd.power.clamp(0.0, 1.0);
        // Realistic arcade-scaled ball speed: ~6.8 m/s (soft) to ~14.2 m/s (cranker strike)
        let speed = 6.8 + power * 7.4;
        let angle = cmd.aim_angle.clamp(-0.32, 0.32);
        let fwd = Vec3::new(angle.sin(), 0.0, -angle.cos());
        let right = Vec3::new(angle.cos(), 0.0, angle.sin());

        // Subtle physical loft right past the foul line so the ball touches down with weight
        ball.pos.y = BALL_RADIUS + 0.065 + power * 0.045;
        ball.vel = fwd * speed + Vec3::new(0.0, 0.45 + power * 0.25, 0.0);
        ball.grounded = false;

        // Initial rev rate:
        // - Forward roll component starts slightly underspun (~55% of pure roll) so it skids in oil first
        // - Axis rotation (side roll around forward axis) drives true Coulomb hook on the dry backend!
        //   Note: contact point is r = (0, -R, 0). v_slip = v + omega x r.
        //   For omega = s * fwd: omega x (0, -R, 0) = s * R * (fwd x -Y) = -s * R * right.
        //   Friction opposes v_slip -> F_f points +s * right!
        //   So positive `spin` (+right hook) corresponds to positive omega along `fwd`.
        let forward_roll_omega = -right * (speed / BALL_RADIUS) * 0.52;
        let side_rev_rate = cmd.spin.clamp(-1.0, 1.0) * (52.0 + power * 24.0);
        let side_roll_omega = fwd * side_rev_rate;
        // Slight top-axis spin for visual realism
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
    /// Center of mass position in world space.
    pub com: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    pub ang_vel: Vec3,
    pub knocked: bool,
    pub hit: bool,
    /// True once swept off the lane between Roll 1 and Roll 2 of a frame.
    pub removed: bool,
    pub idle_phase: f32,
    pub variant: u8,
}

impl ElfPin {
    fn new(id: usize, x: f32, z: f32, idle_phase: f32, variant: u8) -> Self {
        let home = Vec3::new(x, 0.0, z);
        Self {
            id,
            home_pos: home,
            com: Vec3::new(x, ELF_COM_Y, z),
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

    /// World-space position of the elf's boots (origin of the procedural elf mesh).
    pub fn boots_pos(&self) -> Vec3 {
        self.com - self.rot * Vec3::new(0.0, ELF_COM_Y, 0.0)
    }

    /// Model matrix placing the boot-origin elf mesh accurately at this rigid body's COM & orientation.
    pub fn render_transform(&self) -> Mat4 {
        Mat4::from_translation(self.com)
            * Mat4::from_quat(self.rot)
            * Mat4::from_translation(Vec3::new(0.0, -ELF_COM_Y, 0.0))
    }

    /// Inverse inertia tensor in world space: `R * I_local^-1 * R^T`.
    fn world_inv_inertia(&self) -> Mat3 {
        let r = Mat3::from_quat(self.rot);
        let inv_local = Mat3::from_diagonal(ELF_INV_INERTIA_LOCAL);
        r * inv_local * r.transpose()
    }

    /// World-space 3D capsule endpoints `(bottom, top)`.
    fn capsule_segment(&self) -> (Vec3, Vec3) {
        let up = self.rot * Vec3::Y;
        let a = self.com + up * (ELF_SEG_A_Y - ELF_COM_Y);
        let b = self.com + up * (ELF_SEG_B_Y - ELF_COM_Y);
        (a, b)
    }

    /// World-space velocity at an arbitrary world-space point `p` on this rigid body.
    fn velocity_at(&self, world_point: Vec3) -> Vec3 {
        self.vel + self.ang_vel.cross(world_point - self.com)
    }

    /// Apply a world-space impulse `j` at `world_point` using the true world inverse inertia tensor.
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
            standing_at_roll_start: 10,
            events: Vec::new(),
            rng: Rng::new(seed),
        };
        sim.reset_rack();
        sim
    }

    pub fn set_oil_profile(&mut self, oil: OilProfile) {
        self.oil = oil;
    }

    pub fn reset_rack(&mut self) {
        self.phase = Phase::Aiming;
        self.start_x = 0.0;
        self.ball = Ball::at_start(self.start_x);
        self.throw_elapsed = 0.0;
        self.settle_timer = 0.0;
        self.impacts = 0;
        self.events.clear();

        self.elves.clear();
        let mut id = 0;
        for row in 0..4 {
            let count = row + 1;
            let z = HEAD_PIN_Z - (row as f32) * PIN_DZ;
            let row_width = (count - 1) as f32 * PIN_DX;
            for col in 0..count {
                let x = -row_width * 0.5 + (col as f32) * PIN_DX;
                let phase = self.rng.range_f32(0.0, std::f32::consts::TAU);
                let variant = crate::personality::profile_for(id).archetype;
                self.elves.push(ElfPin::new(id, x, z, phase, variant));
                id += 1;
            }
        }
        self.standing_at_roll_start = self.elves.len();
    }

    /// Prepare the lane for the next roll: either a full 10-elf rack or sweeping fallen elves for a spare attempt.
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
        self.events.clear();

        for elf in &mut self.elves {
            if elf.knocked || elf.removed {
                elf.removed = true;
                elf.knocked = true;
                elf.vel = Vec3::ZERO;
                elf.ang_vel = Vec3::ZERO;
            } else {
                // Steady surviving standing elves cleanly upright at their resting XZ spot
                elf.com.y = ELF_COM_Y;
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
        self.events.clear();
    }

    /// Number of elves knocked down across the whole rack (including swept elves).
    pub fn knocked_count(&self) -> usize {
        self.elves.iter().filter(|e| e.knocked || e.removed).count()
    }

    /// Number of elves still standing right now.
    pub fn standing_count(&self) -> usize {
        self.elves.len() - self.knocked_count()
    }

    /// Number of elves knocked down specifically by the current/latest roll.
    pub fn knocked_this_roll(&self) -> u8 {
        self.standing_at_roll_start
            .saturating_sub(self.standing_count()) as u8
    }

    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;

        if self.phase != Phase::Rolling {
            return;
        }

        self.throw_elapsed += dt;

        // 2x physics substeps (240 Hz) keep fast ball-pin & pin-pin capsule contacts rock-solid
        let sub_dt = dt * 0.5;
        let oil = self.oil;
        for _ in 0..2 {
            let had_impacts = self.impacts > 0;
            if let Some(ev) = step_ball_physics(&mut self.ball, sub_dt, had_impacts, oil) {
                self.events.push(ev);
            }
            self.resolve_ball_elf_collisions();
            self.step_elves(sub_dt);
            self.resolve_elf_elf_collisions();
            self.resolve_elf_floor_and_walls(sub_dt);
        }

        self.update_knocked_flags();

        // Detect when throw has settled — wait dramatically if an elf is still wobbling/teetering!
        let ball_done = self.ball.pos.z <= PIT_BACK_Z + BALL_RADIUS + 0.22
            || self.ball.vel.length() < 0.30;
        let max_elf_lin = self
            .elves
            .iter()
            .filter(|e| !e.removed)
            .map(|e| e.vel.length())
            .fold(0.0_f32, f32::max);
        let max_elf_ang = self
            .elves
            .iter()
            .filter(|e| !e.removed)
            .map(|e| e.ang_vel.length())
            .fold(0.0_f32, f32::max);
        let any_wobbling = self.elves.iter().any(|e| {
            if e.removed || e.knocked || !e.hit {
                return false;
            }
            let up_y = (e.rot * Vec3::Y).y;
            up_y < 0.992 || e.ang_vel.length() > 0.45
        });

        let calm = ball_done && max_elf_lin < 0.28 && max_elf_ang < 0.75 && !any_wobbling;
        if calm || self.throw_elapsed > 4.6 {
            self.settle_timer += dt;
            if self.settle_timer >= 0.42 || self.throw_elapsed > 5.2 {
                self.phase = Phase::Result;
            }
        } else {
            self.settle_timer = 0.0;
        }
    }

    fn resolve_ball_elf_collisions(&mut self) {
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
            let normal = diff / dist; // Points from ball -> elf
            let penetration = min_dist - dist;

            // Positional correction weighted by inverse mass (ball barely moves, elf separates cleanly)
            let inv_mass_sum = BALL_INV_MASS + ELF_INV_MASS;
            ball.pos -= normal * (penetration * (BALL_INV_MASS / inv_mass_sum));
            elf.com += normal * (penetration * (ELF_INV_MASS / inv_mass_sum));

            // Exact 3D contact point between sphere surface and capsule surface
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
            let ang_term_ball = (r_ball.cross(normal) * BALL_INV_INERTIA)
                .cross(r_ball)
                .dot(normal);
            let ang_term_elf = (inv_i_elf * r_elf.cross(normal))
                .cross(r_elf)
                .dot(normal);

            let restitution = 0.62;
            let denom = inv_mass_sum + ang_term_ball + ang_term_elf;
            let j_mag = -(1.0 + restitution) * vn / denom.max(1e-5);
            let j_normal = normal * j_mag;

            // Tangential friction impulse at contact transfers ball hook spin into pin side-kick!
            let tangent_vel = rel_vel - normal * vn;
            let t_speed = tangent_vel.length();
            let j_friction = if t_speed > 1e-4 {
                let t_dir = tangent_vel / t_speed;
                let t_ang_ball = (r_ball.cross(t_dir) * BALL_INV_INERTIA)
                    .cross(r_ball)
                    .dot(t_dir);
                let t_ang_elf = (inv_i_elf * r_elf.cross(t_dir)).cross(r_elf).dot(t_dir);
                let jt = (-t_speed / (inv_mass_sum + t_ang_ball + t_ang_elf).max(1e-5))
                    .clamp(-0.28 * j_mag, 0.28 * j_mag);
                t_dir * jt
            } else {
                Vec3::ZERO
            };

            let total_j = j_normal + j_friction;

            // Apply equal-and-opposite 3D impulses (ball retains heavy momentum with realistic deflection)
            ball.vel -= total_j * BALL_INV_MASS;
            ball.ang_vel -= r_ball.cross(total_j) * BALL_INV_INERTIA * 0.45;
            elf.apply_impulse(total_j, contact_pt);

            let hit_strength = (-vn).min(16.0);
            elf.hit = true;
            self.impacts += 1;
            if hit_strength > 0.4 {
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

            // Linear integration with gravity
            elf.vel.y -= GRAVITY * dt;
            elf.com += elf.vel * dt;

            // Mild aerodynamic drag
            let air_lin = (1.0 - 0.14 * dt).max(0.0);
            let air_ang = (1.0 - 0.28 * dt).max(0.0);
            elf.vel *= air_lin;
            elf.ang_vel *= air_ang;

            // Angular integration (exact quaternion exponential step)
            let ang_speed = elf.ang_vel.length();
            if ang_speed > 1e-5 {
                let capped = ang_speed.min(28.0);
                let axis = elf.ang_vel / ang_speed;
                let dq = Quat::from_axis_angle(axis, capped * dt);
                elf.rot = (dq * elf.rot).normalize();
            }
        }
    }

    fn resolve_elf_elf_collisions(&mut self) {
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
                let normal = diff / dist; // From elf i -> elf j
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

                let restitution = 0.68; // Snappy hardwood pin-to-pin bounce
                let j_mag = -(1.0 + restitution) * vn / (2.0 * ELF_INV_MASS + ang_i + ang_j).max(1e-5);
                let j_normal = normal * j_mag;

                // Pin-to-pin contact friction
                let tangent_vel = rel_vel - normal * vn;
                let t_speed = tangent_vel.length();
                let j_fric = if t_speed > 1e-4 {
                    let t_dir = tangent_vel / t_speed;
                    let ti = (inv_ii * ri.cross(t_dir)).cross(ri).dot(t_dir);
                    let tj = (inv_ij * rj.cross(t_dir)).cross(rj).dot(t_dir);
                    let jt = (-t_speed / (2.0 * ELF_INV_MASS + ti + tj).max(1e-5))
                        .clamp(-0.22 * j_mag, 0.22 * j_mag);
                    t_dir * jt
                } else {
                    Vec3::ZERO
                };

                let total_j = j_normal + j_fric;
                self.elves[i].apply_impulse(-total_j, contact_pt);
                self.elves[j].apply_impulse(total_j, contact_pt);

                let impact_speed = (-vn).min(12.0);
                if impact_speed > 0.35 {
                    self.elves[i].hit = true;
                    self.elves[j].hit = true;
                    self.impacts += 1;
                    self.events.push(SimEvent::ElfElfHit {
                        intensity: (impact_speed / 10.0).clamp(0.12, 0.9),
                    });
                }
            }
        }
    }

    /// Multi-point floor contact (4 boot-rim points + torso + head) gives realistic wobble,
    /// tipping, side-rolling without clipping, lively kickback walls, and a soft back curtain.
    fn resolve_elf_floor_and_walls(&mut self, dt: f32) {
        // Sample points in elf-local space relative to COM: (local_offset, sphere_radius)
        // 4 boot-rim corners give a genuine circular standing base of radius ~0.088m!
        const BASE_R: f32 = 0.088;
        const BASE_Y: f32 = -ELF_COM_Y;
        const CONTACTS: [(Vec3, f32); 6] = [
            (Vec3::new(BASE_R, BASE_Y, 0.0), 0.0),
            (Vec3::new(-BASE_R, BASE_Y, 0.0), 0.0),
            (Vec3::new(0.0, BASE_Y, BASE_R), 0.0),
            (Vec3::new(0.0, BASE_Y, -BASE_R), 0.0),
            // Mid-torso & head spheres prevent any floor clipping when toppled flat
            (Vec3::new(0.0, 0.34 - ELF_COM_Y, 0.0), 0.128),
            (Vec3::new(0.0, 0.56 - ELF_COM_Y, 0.0), 0.105),
        ];

        for elf in &mut self.elves {
            if elf.removed || (!elf.hit && !elf.knocked) {
                continue;
            }

            let floor_y = floor_height_at(elf.com.x, elf.com.z);
            let mut grounded_contacts = 0u32;

            for &(local_off, radius) in &CONTACTS {
                let world_pt = elf.com + elf.rot * local_off;
                let contact_bottom_y = world_pt.y - radius;
                let pen = floor_y - contact_bottom_y;
                if pen <= 0.0 {
                    continue;
                }
                grounded_contacts += 1;

                // Softly separate penetration
                elf.com.y += pen * 0.72;
                let contact_pt = Vec3::new(world_pt.x, floor_y, world_pt.z);
                let r = contact_pt - elf.com;

                let v_pt = elf.velocity_at(contact_pt);
                let vn = v_pt.y; // Floor normal is +Y
                if vn < 0.0 {
                    let inv_i = elf.world_inv_inertia();
                    let ang_term = (inv_i * r.cross(Vec3::Y)).cross(r).y;
                    let restitution = if vn < -1.4 { 0.24 } else { 0.0 };
                    let jn = -(1.0 + restitution) * vn / (ELF_INV_MASS + ang_term).max(1e-5);
                    elf.apply_impulse(Vec3::new(0.0, jn, 0.0), contact_pt);

                    // Coulomb sliding friction on the waxed lane / pit floor
                    let v_horiz = Vec3::new(v_pt.x, 0.0, v_pt.z);
                    let h_speed = v_horiz.length();
                    if h_speed > 1e-4 {
                        let t_dir = v_horiz / h_speed;
                        let t_ang = (inv_i * r.cross(t_dir)).cross(r).dot(t_dir);
                        let mu = if elf.com.z < DECK_END_Z { 0.55 } else { 0.28 };
                        let jt = (-h_speed / (ELF_INV_MASS + t_ang).max(1e-5))
                            .clamp(-mu * jn, mu * jn);
                        elf.apply_impulse(t_dir * jt, contact_pt);
                    }
                }
            }

            if grounded_contacts > 0 {
                // Gentle rolling resistance & spin damping so fallen elves settle smoothly
                let lin_damp = (1.0 - 1.35 * dt).max(0.0);
                let ang_damp = (1.0 - 2.1 * dt).max(0.0);
                elf.vel.x *= lin_damp;
                elf.vel.z *= lin_damp;
                elf.ang_vel *= ang_damp;

                // Sleep micro-jitter on standing elves that recovered from a gentle wobble
                let up_y = (elf.rot * Vec3::Y).y;
                if up_y > 0.985 && elf.vel.length() < 0.08 && elf.ang_vel.length() < 0.35 {
                    elf.vel = Vec3::ZERO;
                    elf.ang_vel *= (1.0 - 10.0 * dt).max(0.0);
                }
            }

            // Hardwood / ice side kickbacks (lively bounce can send a flying elf back into corner pins!)
            let wall_x = PIT_HALF_WIDTH - ELF_RADIUS * 1.15;
            if elf.com.x.abs() > wall_x {
                let sign = elf.com.x.signum();
                elf.com.x = sign * wall_x;
                let impact = elf.vel.x * sign;
                if impact > 0.0 {
                    elf.vel.x = -elf.vel.x * self.oil.kickback_restitution;
                    elf.vel.z *= 0.88;
                    elf.ang_vel *= 0.85;
                    if impact > 1.2 {
                        self.events.push(SimEvent::KickbackHit {
                            intensity: (impact / 10.0).clamp(0.15, 0.9),
                        });
                    }
                }
            }

            // Soft padded back curtain absorbs impact energy cleanly
            let back_z = PIT_BACK_Z + ELF_RADIUS * 1.25;
            if elf.com.z < back_z {
                elf.com.z = back_z;
                if elf.vel.z < 0.0 {
                    elf.vel.z = -elf.vel.z * 0.16;
                    elf.vel.x *= 0.55;
                    elf.ang_vel *= 0.65;
                }
            }
        }
    }

    fn update_knocked_flags(&mut self) {
        for elf in &mut self.elves {
            if elf.knocked || elf.removed {
                continue;
            }
            let up_y = (elf.rot * Vec3::Y).y;
            let in_pit_or_gutter =
                elf.com.x.abs() > LANE_HALF_WIDTH + 0.05 || elf.com.z < DECK_END_Z - 0.15;
            // Count as knocked once tilted past ~55 degrees or tumbled off the deck into gutter/pit
            if up_y < 0.57 || in_pit_or_gutter {
                elf.knocked = true;
            }
        }
    }

    /// Predict the curved trajectory preview using the default oil profile.
    pub fn predict_preview_points(cmd: ThrowCommand, count: usize) -> Vec<Vec3> {
        Self::predict_preview_points_with_oil(cmd, count, OilProfile::default())
    }

    /// Predict the curved trajectory preview using the exact same Skid -> Hook -> Roll physics for any alley!
    pub fn predict_preview_points_with_oil(
        cmd: ThrowCommand,
        count: usize,
        oil: OilProfile,
    ) -> Vec<Vec3> {
        let mut ball = Ball::from_throw(cmd);
        let dt = 1.0 / 120.0;
        let mut pts = Vec::with_capacity(count);
        let mut step_counter = 0;

        while pts.len() < count && step_counter < 360 {
            let _ = step_ball_physics(&mut ball, dt, false, oil);
            step_counter += 1;

            if ball.pos.z < HEAD_PIN_Z + 0.35 || ball.in_gutter {
                break;
            }
            if step_counter % 8 == 0 {
                pts.push(Vec3::new(ball.pos.x, 0.045, ball.pos.z));
            }
        }
        pts
    }
}

/// Lane / gutter / pit deck elevation at `(x, z)`.
fn floor_height_at(x: f32, z: f32) -> f32 {
    if z < DECK_END_Z {
        -0.065 // Recessed pit apron behind the pin deck
    } else if x.abs() > LANE_HALF_WIDTH + 0.02 {
        -0.055 // Gutter trough
    } else {
        0.0 // Waxed maple bowling lane
    }
}

/// Pure Skid -> Hook -> Roll rigid-body step for the bowling ball.
/// Shared identically by live simulation and trajectory preview!
fn step_ball_physics(
    ball: &mut Ball,
    dt: f32,
    had_impacts: bool,
    oil: OilProfile,
) -> Option<SimEvent> {
    let mut emitted = None;

    if !ball.in_gutter {
        // Gravity + subtle release loft landing on the lane
        if !ball.grounded {
            ball.vel.y -= GRAVITY * dt;
        }

        ball.pos += ball.vel * dt;

        let surface_y = if ball.pos.z < DECK_END_Z { -0.065 } else { 0.0 };
        let ground_center_y = surface_y + BALL_RADIUS;

        if ball.pos.y <= ground_center_y {
            let impact_vy = -ball.vel.y;
            ball.pos.y = ground_center_y;
            if !ball.grounded && impact_vy > 0.85 {
                emitted = Some(SimEvent::BallLanded {
                    intensity: (impact_vy / 3.5).clamp(0.2, 0.85),
                });
            }
            if impact_vy > 1.25 {
                // Tiny damped wood bounce on a hard loft
                ball.vel.y = impact_vy * 0.16;
            } else {
                ball.vel.y = 0.0;
                ball.grounded = true;
            }

            // Coulomb contact-point friction: Skid (oil) -> Hook (dry backend) -> Pure Roll!
            let r_contact = Vec3::new(0.0, -BALL_RADIUS, 0.0);
            let v_contact = Vec3::new(ball.vel.x, 0.0, ball.vel.z) + ball.ang_vel.cross(r_contact);
            let v_slip = Vec3::new(v_contact.x, 0.0, v_contact.z);
            let slip_speed = v_slip.length();

            // Per-alley oil-to-dry friction transition
            let dry_t = ((oil.oil_end_z - ball.pos.z) / oil.transition_len.max(0.2)).clamp(0.0, 1.0);
            let mu = oil.mu_oil + dry_t * (oil.mu_dry - oil.mu_oil);

            if slip_speed > 0.04 {
                let max_j = mu * BALL_MASS * GRAVITY * dt;
                let stop_slip_j =
                    slip_speed / (BALL_INV_MASS + BALL_RADIUS * BALL_RADIUS * BALL_INV_INERTIA);
                let j_mag = max_j.min(stop_slip_j);
                let j_fric = -(v_slip / slip_speed) * j_mag;

                ball.vel += j_fric * BALL_INV_MASS;
                ball.ang_vel += r_contact.cross(j_fric) * BALL_INV_INERTIA;
            } else {
                // Pure roll phase: low rolling resistance preserves heavy pin-carry drive!
                let roll_drag = (1.0 - oil.roll_drag * dt).max(0.0);
                ball.vel.x *= roll_drag;
                ball.vel.z *= roll_drag;
                ball.ang_vel.x = ball.vel.z / BALL_RADIUS;
                ball.ang_vel.z = -ball.vel.x / BALL_RADIUS;
            }

            // Mild Y-spin decay on wood
            ball.ang_vel.y *= (1.0 - 0.45 * dt).max(0.0);
        }

        // Only enter gutter if ball rolls off the lane edge BEFORE reaching the pin rack
        if !had_impacts
            && ball.pos.x.abs() > LANE_HALF_WIDTH + 0.035
            && ball.pos.z > HEAD_PIN_Z + 0.45
        {
            ball.in_gutter = true;
            ball.vel.x = 0.0;
            ball.ang_vel.z = 0.0;
            ball.ang_vel.y = 0.0;
            emitted = Some(SimEvent::GutterEntered);
        }
    } else {
        // Gutter channel physics: ball drops into trough and rolls straight to the pit
        let target_x = ball.pos.x.signum() * GUTTER_CENTER_X;
        ball.pos.x += (target_x - ball.pos.x) * (14.0 * dt).min(1.0);
        ball.pos.y += ((BALL_RADIUS - 0.06) - ball.pos.y) * (16.0 * dt).min(1.0);
        ball.vel.x = 0.0;
        ball.vel.y = 0.0;
        ball.vel.z *= (1.0 - 0.16 * dt).max(0.0);
        ball.pos += ball.vel * dt;
        ball.ang_vel = Vec3::new(ball.vel.z / BALL_RADIUS, 0.0, 0.0);
    }

    // Soft back pit cushion & side kickback walls
    if ball.pos.z < PIT_BACK_Z + BALL_RADIUS {
        ball.pos.z = PIT_BACK_Z + BALL_RADIUS;
        if ball.vel.z < 0.0 {
            ball.vel.z = -ball.vel.z * 0.10;
            ball.vel.x *= 0.35;
            ball.ang_vel *= 0.35;
        }
    }
    if ball.pos.x.abs() > PIT_HALF_WIDTH - BALL_RADIUS {
        ball.pos.x = ball.pos.x.signum() * (PIT_HALF_WIDTH - BALL_RADIUS);
        ball.vel.x *= -0.35;
    }

    // Integrate physical ball rotation from true 3D angular velocity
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

/// Exact closest points between two 3D line segments `[p1, q1]` and `[p2, q2]` (Ericson).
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

    fn run_throw(seed: u64, cmd: ThrowCommand) -> BowlingSim {
        let mut sim = BowlingSim::new(seed);
        sim.launch(cmd);
        let dt = 1.0 / 120.0;
        for _ in 0..900 {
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
        assert_eq!(sim.knocked_count(), 0);
        for elf in &sim.elves {
            assert!(
                elf.com.x.abs() + ELF_RADIUS < LANE_HALF_WIDTH,
                "elf {} out of lane bounds: x={}",
                elf.id,
                elf.com.x
            );
            assert!((elf.boots_pos().y).abs() < 1e-5);
        }
    }

    #[test]
    fn strong_pocket_throw_scatters_many_elves_and_settles() {
        let sim = run_throw(
            7,
            ThrowCommand {
                start_x: 0.22,
                power: 0.92,
                aim_angle: 0.015,
                spin: -0.45,
            },
        );
        assert_eq!(sim.phase, Phase::Result);
        assert!(
            !sim.ball.in_gutter,
            "ball that struck the elf rack must not be flagged as a gutter ball"
        );
        assert!(
            sim.knocked_count() >= 7,
            "expected strong hooking pocket throw to knock at least 7 elves, got {}",
            sim.knocked_count()
        );
    }

    #[test]
    fn wide_throw_enters_gutter_and_knocks_zero_elves() {
        let sim = run_throw(
            7,
            ThrowCommand {
                start_x: 0.55,
                power: 0.7,
                aim_angle: 0.28,
                spin: 0.0,
            },
        );
        assert_eq!(sim.phase, Phase::Result);
        assert!(sim.ball.in_gutter, "wide throw should enter gutter");
        assert_eq!(sim.knocked_count(), 0);
        assert_eq!(sim.knocked_this_roll(), 0);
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
        let right_hook = BowlingSim::predict_preview_points(
            ThrowCommand {
                start_x: 0.0,
                power: 0.72,
                aim_angle: 0.0,
                spin: 0.85,
            },
            16,
        );
        let mid_left = left_hook[left_hook.len() / 2].x;
        let end_left = left_hook.last().unwrap().x;
        assert!(end_left < -0.18, "expected clear left hook, got {end_left}");
        // Dry backend should produce stronger late break than the oiled first half!
        assert!(
            (end_left - mid_left).abs() > mid_left.abs(),
            "hook should break harder in dry backend: mid={mid_left}, end={end_left}"
        );
        assert!(right_hook.last().unwrap().x > 0.18);
    }

    #[test]
    fn spare_sweep_removes_knocked_and_keeps_standing_elves() {
        let mut sim = run_throw(
            7,
            ThrowCommand {
                start_x: -0.60,
                power: 0.35,
                aim_angle: 0.0,
                spin: 0.0,
            },
        );
        let knocked_r1 = sim.knocked_this_roll() as usize;
        assert!(
            knocked_r1 > 0 && knocked_r1 < 10,
            "expected partial knock on outer edge throw, got {knocked_r1}"
        );
        let remaining_before = sim.standing_count();

        sim.prepare_next_roll(false);
        assert_eq!(sim.phase, Phase::Aiming);
        assert_eq!(sim.standing_count(), remaining_before);
        assert_eq!(sim.elves.iter().filter(|e| e.removed).count(), knocked_r1);
    }

    #[test]
    fn gentle_tilt_recovers_via_boot_base_support() {
        let mut sim = BowlingSim::new(99);
        // Slightly tilt head elf (~10 degrees) without huge angular velocity -> should wobble & recover!
        sim.phase = Phase::Rolling;
        sim.ball.pos.z = PIT_BACK_Z;
        sim.ball.vel = Vec3::ZERO;
        let head = &mut sim.elves[0];
        head.hit = true;
        head.rot = Quat::from_rotation_z(0.16);

        let dt = 1.0 / 120.0;
        for _ in 0..360 {
            sim.step(dt);
        }
        assert!(
            !sim.elves[0].knocked,
            "gentle 9-deg tilt should recover upright on boot base, up_y={}",
            (sim.elves[0].rot * Vec3::Y).y
        );
    }

    #[test]
    fn fallen_elves_do_not_sink_through_lane_floor() {
        let sim = run_throw(
            7,
            ThrowCommand {
                start_x: 0.05,
                power: 0.90,
                aim_angle: 0.0,
                spin: -0.2,
            },
        );
        for elf in &sim.elves {
            let floor_y = floor_height_at(elf.com.x, elf.com.z);
            assert!(
                elf.com.y >= floor_y + 0.07,
                "elf {} sank too low into floor: com.y={}, floor_y={}",
                elf.id,
                elf.com.y,
                floor_y
            );
        }
    }

    #[test]
    fn simulation_is_deterministic_for_same_seed_and_throw() {
        let cmd = ThrowCommand {
            start_x: -0.1,
            power: 0.85,
            aim_angle: 0.02,
            spin: 0.35,
        };
        let a = run_throw(1234, cmd);
        let b = run_throw(1234, cmd);
        assert_eq!(a.knocked_count(), b.knocked_count());
        for (ea, eb) in a.elves.iter().zip(b.elves.iter()) {
            assert!((ea.com - eb.com).length() < 1e-5);
        }
    }

    #[test]
    fn alley_oil_profiles_produce_distinct_hook_timings() {
        use crate::levels::AlleyId;
        let cmd = ThrowCommand {
            start_x: 0.0,
            power: 0.72,
            aim_angle: 0.0,
            spin: -0.85,
        };
        let ice = BowlingSim::predict_preview_points_with_oil(
            cmd,
            16,
            AlleyId::GlacierCavern.oil_profile(),
        );
        let oak = BowlingSim::predict_preview_points_with_oil(
            cmd,
            16,
            AlleyId::SantasWorkshop.oil_profile(),
        );
        // Mid-lane (~halfway): grippy Workshop Oak should have hooked noticeably more than slick Glacier Ice
        let mid_ice = ice[ice.len() / 2].x.abs();
        let mid_oak = oak[oak.len() / 2].x.abs();
        assert!(
            mid_oak > mid_ice * 1.35,
            "expected Workshop Oak to hook earlier than Glacier Ice: oak={mid_oak}, ice={mid_ice}"
        );
    }
}
