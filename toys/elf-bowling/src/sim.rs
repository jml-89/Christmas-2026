use engine::sim::Rng;
use glam::{Quat, Vec3};

pub const LANE_HALF_WIDTH: f32 = 0.92;
pub const GUTTER_CENTER_X: f32 = 1.12;
pub const LANE_START_Z: f32 = 1.4;
pub const BALL_START_Z: f32 = 0.75;
pub const OIL_END_Z: f32 = -8.0;
pub const HEAD_PIN_Z: f32 = -12.2;
pub const PIT_BACK_Z: f32 = -14.85;
pub const PIT_HALF_WIDTH: f32 = 1.32;

pub const BALL_RADIUS: f32 = 0.165;
pub const BALL_MASS: f32 = 6.2;

pub const ELF_RADIUS: f32 = 0.145;
pub const ELF_HEIGHT: f32 = 0.68;
pub const ELF_MASS: f32 = 1.0;

pub const PIN_DX: f32 = 0.44;
pub const PIN_DZ: f32 = 0.39;

const GRAVITY: f32 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Aiming,
    Rolling,
    Result,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SimEvent {
    BallElfHit { intensity: f32, elf_id: usize },
    ElfElfHit { intensity: f32 },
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
    pub spin: f32,
    pub in_gutter: bool,
    pub launched: bool,
}

impl Ball {
    pub fn at_start(start_x: f32) -> Self {
        Self {
            pos: Vec3::new(start_x.clamp(-0.62, 0.62), BALL_RADIUS, BALL_START_Z),
            vel: Vec3::ZERO,
            rot: Quat::IDENTITY,
            spin: 0.0,
            in_gutter: false,
            launched: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ElfPin {
    pub id: usize,
    pub home_pos: Vec3,
    pub pos: Vec3,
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
            pos: home,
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
        let local_com = Vec3::new(0.0, ELF_HEIGHT * 0.42, 0.0);
        self.pos + self.rot * local_com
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
            standing_at_roll_start: 10,
            events: Vec::new(),
            rng: Rng::new(seed),
        };
        sim.reset_rack();
        sim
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
                let variant = (id % 3) as u8;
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
                // Steady surviving standing elves cleanly upright for the spare shot
                elf.pos.y = 0.0;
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
        self.ball = Ball::at_start(self.start_x);

        let speed = 7.6 + cmd.power.clamp(0.0, 1.0) * 8.6; // 7.6 .. 16.2 m/s
        let angle = cmd.aim_angle.clamp(-0.32, 0.32);
        let dir = Vec3::new(angle.sin(), 0.0, -angle.cos());

        self.ball.vel = dir * speed;
        self.ball.spin = cmd.spin.clamp(-1.0, 1.0);
        self.ball.launched = true;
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
        self.step_ball(dt);
        self.resolve_ball_elf_collisions();
        self.step_elves(dt);
        self.resolve_elf_elf_collisions();
        self.update_knocked_flags();

        // Detect when throw has settled
        let ball_done = self.ball.pos.z <= PIT_BACK_Z + BALL_RADIUS + 0.18
            || self.ball.vel.length() < 0.35;
        let max_elf_speed = self
            .elves
            .iter()
            .filter(|e| !e.removed)
            .map(|e| e.vel.length())
            .fold(0.0_f32, f32::max);

        if (ball_done && max_elf_speed < 0.55) || self.throw_elapsed > 3.8 {
            self.settle_timer += dt;
            if self.settle_timer >= 0.45 || self.throw_elapsed > 4.2 {
                self.phase = Phase::Result;
            }
        } else {
            self.settle_timer = 0.0;
        }
    }

    fn step_ball(&mut self, dt: f32) {
        let ball = &mut self.ball;
        let had_impacts = self.impacts > 0;
        let mut entered_gutter = false;

        if !ball.in_gutter {
            // Oil pattern: low friction near start, strong dry-lane hook near pins
            let in_dry_backend = ball.pos.z < OIL_END_Z;
            let hook_accel = if in_dry_backend { 2.45 } else { 0.42 };
            let speed_z = (-ball.vel.z).max(0.0);
            if speed_z > 1.5 && ball.pos.z > HEAD_PIN_Z - 1.2 {
                ball.vel.x += ball.spin * hook_accel * dt;
                ball.spin *= (1.0 - 0.18 * dt).max(0.0);
            }

            let drag = if in_dry_backend { 0.08 } else { 0.03 };
            ball.vel.x *= (1.0 - drag * dt).max(0.0);
            ball.vel.z *= (1.0 - drag * dt).max(0.0);

            if !had_impacts
                && ball.pos.x.abs() > LANE_HALF_WIDTH + 0.03
                && ball.pos.z > HEAD_PIN_Z + 0.45
            {
                ball.in_gutter = true;
                ball.vel.x = 0.0;
                ball.spin = 0.0;
                entered_gutter = true;
            }
        } else {
            let target_x = ball.pos.x.signum() * GUTTER_CENTER_X;
            ball.pos.x += (target_x - ball.pos.x) * (12.0 * dt).min(1.0);
            ball.pos.y += ((BALL_RADIUS - 0.065) - ball.pos.y) * (14.0 * dt).min(1.0);
            ball.vel.x = 0.0;
            ball.vel.z *= (1.0 - 0.14 * dt).max(0.0);
        }

        ball.pos += ball.vel * dt;

        if !ball.in_gutter {
            ball.pos.y = BALL_RADIUS;
        }

        if ball.pos.z < PIT_BACK_Z + BALL_RADIUS {
            ball.pos.z = PIT_BACK_Z + BALL_RADIUS;
            ball.vel.z = (-ball.vel.z * 0.14).min(0.45);
            ball.vel.x *= 0.35;
        }
        if ball.pos.x.abs() > PIT_HALF_WIDTH - BALL_RADIUS {
            ball.pos.x = ball.pos.x.signum() * (PIT_HALF_WIDTH - BALL_RADIUS);
            ball.vel.x *= -0.35;
        }

        let omega = Vec3::new(
            ball.vel.z / BALL_RADIUS,
            -ball.spin * 6.0,
            -ball.vel.x / BALL_RADIUS,
        );
        let omega_len = omega.length();
        if omega_len > 1e-4 {
            let dq = Quat::from_axis_angle(omega / omega_len, omega_len * dt);
            ball.rot = (dq * ball.rot).normalize();
        }

        if entered_gutter {
            self.events.push(SimEvent::GutterEntered);
        }
    }

    fn resolve_ball_elf_collisions(&mut self) {
        let ball = &mut self.ball;
        for elf in &mut self.elves {
            if elf.removed {
                continue;
            }
            let elf_com = elf.center_of_mass();
            let diff = Vec3::new(elf_com.x - ball.pos.x, 0.0, elf_com.z - ball.pos.z);
            let dist_sq = diff.length_squared();
            let min_dist = BALL_RADIUS + ELF_RADIUS;

            let y_overlap = (elf_com.y - ball.pos.y).abs() < (BALL_RADIUS + ELF_HEIGHT * 0.45);
            if !y_overlap || dist_sq >= min_dist * min_dist || dist_sq < 1e-8 {
                continue;
            }

            let dist = dist_sq.sqrt();
            let normal = diff / dist;

            let penetration = min_dist - dist;
            elf.pos += normal * penetration;

            let rel_vel = elf.vel - ball.vel;
            let vel_along_normal = rel_vel.dot(normal);
            if vel_along_normal > 0.0 {
                continue;
            }

            let restitution = 0.65;
            let inv_mass_sum = (1.0 / BALL_MASS) + (1.0 / ELF_MASS);
            let j = -(1.0 + restitution) * vel_along_normal / inv_mass_sum;
            let impulse = normal * j;

            ball.vel -= impulse * (1.0 / BALL_MASS) * 0.65;
            let mut elf_dv = impulse * (1.0 / ELF_MASS);
            let hit_strength = (-vel_along_normal).min(16.0);
            elf_dv.y += 1.6 + hit_strength * 0.24;
            elf.vel += elf_dv;

            let spin_axis = Vec3::Y.cross(normal).normalize_or_zero();
            let twist = (ball.pos.x - elf.pos.x) * 4.5 + ball.spin * 5.0;
            elf.ang_vel += spin_axis * (6.0 + hit_strength * 0.85) + Vec3::new(0.0, twist, 0.0);

            elf.hit = true;
            self.impacts += 1;
            self.events.push(SimEvent::BallElfHit {
                intensity: (hit_strength / 14.0).clamp(0.15, 1.0),
                elf_id: elf.id,
            });
        }
    }

    fn step_elves(&mut self, dt: f32) {
        for elf in &mut self.elves {
            if elf.removed || (!elf.hit && !elf.knocked) {
                continue;
            }

            elf.vel.y -= GRAVITY * dt;
            elf.pos += elf.vel * dt;

            let up = elf.rot * Vec3::Y;
            if up.y < 0.94 && up.y > 0.05 {
                let topple_axis = Vec3::Y.cross(up).normalize_or_zero();
                if topple_axis.length_squared() > 0.01 {
                    let lean = (1.0 - up.y).clamp(0.0, 1.0);
                    elf.ang_vel += topple_axis * (9.5 * lean + 3.0) * dt;
                }
            }

            let ang_speed = elf.ang_vel.length();
            if ang_speed > 1e-4 {
                let dq = Quat::from_axis_angle(elf.ang_vel / ang_speed, ang_speed * dt);
                elf.rot = (dq * elf.rot).normalize();
            }

            let up = elf.rot * Vec3::Y;
            let min_y = if up.y.abs() > 0.72 { 0.0 } else { ELF_RADIUS * 0.92 };
            if elf.pos.y < min_y {
                elf.pos.y = min_y;
                if elf.vel.y < -1.1 {
                    elf.vel.y = -elf.vel.y * 0.30;
                } else {
                    elf.vel.y = 0.0;
                }
                let friction = (1.0 - 2.9 * dt).max(0.0);
                elf.vel.x *= friction;
                elf.vel.z *= friction;
                elf.ang_vel *= (1.0 - 2.8 * dt).max(0.0);
            } else {
                elf.vel *= (1.0 - 0.12 * dt).max(0.0);
                elf.ang_vel *= (1.0 - 0.22 * dt).max(0.0);
            }

            let wall_x = PIT_HALF_WIDTH - ELF_RADIUS * 1.35;
            if elf.pos.x.abs() > wall_x {
                elf.pos.x = elf.pos.x.signum() * wall_x;
                elf.vel.x = -elf.vel.x * 0.45;
                elf.ang_vel *= 0.85;
            }
            if elf.pos.z < PIT_BACK_Z + ELF_RADIUS * 1.35 {
                elf.pos.z = PIT_BACK_Z + ELF_RADIUS * 1.35;
                elf.vel.z = -elf.vel.z * 0.40;
                elf.vel.y += 0.3;
            }
        }
    }

    fn resolve_elf_elf_collisions(&mut self) {
        let n = self.elves.len();
        let min_dist = ELF_RADIUS * 2.05;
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
                let ci = self.elves[i].center_of_mass();
                let cj = self.elves[j].center_of_mass();
                let diff = Vec3::new(cj.x - ci.x, 0.0, cj.z - ci.z);
                let dist_sq = diff.length_squared();
                if dist_sq >= min_dist_sq || dist_sq < 1e-8 {
                    continue;
                }
                if (ci.y - cj.y).abs() > ELF_HEIGHT * 0.85 {
                    continue;
                }

                let dist = dist_sq.sqrt();
                let normal = diff / dist;
                let pen = (min_dist - dist) * 0.5;
                self.elves[i].pos -= normal * pen;
                self.elves[j].pos += normal * pen;

                let rel_vel = self.elves[j].vel - self.elves[i].vel;
                let vn = rel_vel.dot(normal);
                if vn > 0.0 {
                    continue;
                }

                let restitution = 0.72;
                let impulse_mag = -(1.0 + restitution) * vn * 0.5;
                let impulse = normal * impulse_mag;

                self.elves[i].vel -= impulse;
                self.elves[j].vel += impulse;

                let impact_speed = (-vn).min(12.0);
                if impact_speed > 0.65 {
                    let spin_axis = Vec3::Y.cross(normal).normalize_or_zero();
                    self.elves[j].vel.y += 0.55 + impact_speed * 0.14;
                    self.elves[j].ang_vel += spin_axis * (4.8 + impact_speed * 0.75);
                    self.elves[i].ang_vel -= spin_axis * (2.2 + impact_speed * 0.35);
                    self.elves[i].hit = true;
                    self.elves[j].hit = true;
                    self.impacts += 1;
                    self.events.push(SimEvent::ElfElfHit {
                        intensity: (impact_speed / 11.0).clamp(0.1, 0.9),
                    });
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
            let off_lane =
                elf.pos.x.abs() > LANE_HALF_WIDTH + 0.05 || elf.pos.z < PIT_BACK_Z + 0.35;
            if up_y < 0.64 || off_lane {
                elf.knocked = true;
            }
        }
    }

    /// Predict curved aim preview points along the lane using the exact same oil/hook math.
    pub fn predict_preview_points(cmd: ThrowCommand, count: usize) -> Vec<Vec3> {
        let mut ball = Ball::at_start(cmd.start_x);
        let speed = 7.6 + cmd.power.clamp(0.0, 1.0) * 8.6;
        let angle = cmd.aim_angle.clamp(-0.32, 0.32);
        ball.vel = Vec3::new(angle.sin(), 0.0, -angle.cos()) * speed;
        ball.spin = cmd.spin.clamp(-1.0, 1.0);

        let dt = 1.0 / 60.0;
        let mut pts = Vec::with_capacity(count);
        let mut step_counter = 0;

        while pts.len() < count && step_counter < 240 {
            let in_dry_backend = ball.pos.z < OIL_END_Z;
            let hook_accel = if in_dry_backend { 2.45 } else { 0.42 };
            ball.vel.x += ball.spin * hook_accel * dt;
            ball.spin *= (1.0 - 0.18 * dt).max(0.0);
            ball.pos += ball.vel * dt;
            step_counter += 1;

            if ball.pos.z < HEAD_PIN_Z + 0.3 || ball.pos.x.abs() > LANE_HALF_WIDTH + 0.15 {
                break;
            }
            if step_counter % 4 == 0 {
                pts.push(Vec3::new(ball.pos.x, 0.045, ball.pos.z));
            }
        }
        pts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_throw(seed: u64, cmd: ThrowCommand) -> BowlingSim {
        let mut sim = BowlingSim::new(seed);
        sim.launch(cmd);
        let dt = 1.0 / 120.0;
        for _ in 0..800 {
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
                elf.pos.x.abs() + ELF_RADIUS < LANE_HALF_WIDTH,
                "elf {} out of lane bounds: x={}",
                elf.id,
                elf.pos.x
            );
        }
    }

    #[test]
    fn strong_pocket_throw_scatters_many_elves_and_settles() {
        let sim = run_throw(
            7,
            ThrowCommand {
                start_x: 0.14,
                power: 0.95,
                aim_angle: -0.015,
                spin: -0.25,
            },
        );
        assert_eq!(sim.phase, Phase::Result);
        assert!(
            !sim.ball.in_gutter,
            "ball that struck the elf rack must not be flagged as a gutter ball"
        );
        assert!(
            sim.knocked_count() >= 7,
            "expected pocket throw to knock at least 7 elves, got {}",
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
    fn spare_sweep_removes_knocked_and_keeps_standing_elves() {
        let mut sim = run_throw(
            7,
            ThrowCommand {
                start_x: -0.58,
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
    fn spin_hooks_ball_laterally_in_dry_backend() {
        let left_hook = BowlingSim::predict_preview_points(
            ThrowCommand {
                start_x: 0.0,
                power: 0.65,
                aim_angle: 0.0,
                spin: -0.9,
            },
            14,
        );
        let right_hook = BowlingSim::predict_preview_points(
            ThrowCommand {
                start_x: 0.0,
                power: 0.65,
                aim_angle: 0.0,
                spin: 0.9,
            },
            14,
        );
        assert!(left_hook.last().unwrap().x < -0.15);
        assert!(right_hook.last().unwrap().x > 0.15);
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
            assert!((ea.pos - eb.pos).length() < 1e-5);
        }
    }
}
