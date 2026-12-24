use engine::sim::Rng;
use glam::Vec2;

use crate::cargo::{CargoKind, ShiftMode, altitude_zone, pick_next_cargo};

/// Ground snow height.
pub const SNOW_Y: f32 = 0.0;
/// Sleigh rocking pivot height (runner belly contact).
pub const SLEIGH_PIVOT_Y: f32 = 0.24;
/// Top surface height of the sleigh cargo bed at rest.
pub const SLEIGH_BED_Y: f32 = 1.06;
/// Width of the sleigh cargo deck supporting layer 0.
pub const SLEIGH_BED_WIDTH: f32 = 3.25;
/// Gravity for falling cargo and avalanche debris (m/s^2).
pub const GRAVITY: f32 = 24.0;
/// Crane rope length from trolley pivot to cargo top hook.
pub const CRANE_ROPE_LEN: f32 = 2.45;
/// Vertical clearance from stack top to the crane trolley pivot.
pub const CRANE_PIVOT_CLEARANCE: f32 = 5.15;
/// Horizontal tolerance for a "Dead Center!" precision drop.
pub const PERFECT_TOLERANCE: f32 = 0.17;
/// Maximum dropped/missed gifts before the elves end the loading shift.
pub const MAX_MISSES: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Active stacking: crane swinging or cargo currently falling.
    Playing,
    /// Tower tipped over! Slow-motion present avalanche in progress.
    Collapsing,
    /// Collapse settled or 3 gifts dropped — results card visible.
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameOverReason {
    Avalanche,
    TooManyDrops,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindPhase {
    Calm,
    /// Telegraphing an incoming gust (`gust_target` holds direction and strength).
    Warning,
    Gusting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAlignment {
    DeadCenter,
    Counterbalance,
    Safe,
    Risky,
    Miss,
}

#[derive(Clone, Debug)]
pub struct DropPreview {
    pub points: Vec<Vec2>,
    pub landing: Vec2,
    pub alignment: DropAlignment,
}

#[derive(Clone, Debug)]
pub struct StackedBlock {
    pub kind: CargoKind,
    pub style: u8,
    /// Lateral offset relative to the center of the support surface directly beneath it.
    pub local_x: f32,
    /// World center position (recomputed from sleigh & flex kinematics).
    pub world_pos: Vec2,
    /// World lean angle in radians (positive = leaning right / +X).
    pub world_angle: f32,
    /// World center of this block's top surface.
    pub top_pos: Vec2,
    /// Juicy vertical squash-and-stretch spring (`0.0` at rest, negative = squashed).
    pub squish: f32,
    pub squish_vel: f32,
    /// Stability stress ratio `[0.0 .. 1.0+]` for the joint directly beneath this block.
    pub joint_stress: f32,
}

impl StackedBlock {
    pub fn width(&self) -> f32 {
        self.kind.spec().width
    }

    pub fn height(&self) -> f32 {
        self.kind.spec().height
    }
}

#[derive(Clone, Debug)]
pub struct ActiveDrop {
    pub kind: CargoKind,
    pub style: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    /// Lean angle (positive = tilted right / clockwise).
    pub angle: f32,
    pub ang_vel: f32,
}

/// Free-tumbling cargo piece (missed drops or collapsed avalanche tower blocks).
#[derive(Clone, Debug)]
pub struct DebrisBody {
    pub kind: CargoKind,
    pub style: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub z_offset: f32,
    pub z_vel: f32,
    pub settled: bool,
    pub hit_santa_hat: bool,
    pub from_avalanche: bool,
}

#[derive(Clone, Debug)]
pub enum SimEvent {
    CargoReleased {
        pos: Vec2,
        kind: CargoKind,
    },
    CargoLanded {
        pos: Vec2,
        kind: CargoKind,
        points: u32,
        perfect: bool,
        clutch_save: bool,
        streak: u32,
        offset_x: f32,
    },
    ZoneReached {
        zone_index: usize,
        zone_name: &'static str,
        height_m: f32,
    },
    EdgeGlance {
        pos: Vec2,
    },
    SantaHatBonk {
        pos: Vec2,
    },
    CargoMissed {
        pos: Vec2,
        misses: u32,
        glanced: bool,
    },
    WindWarning {
        direction: f32,
        strength: f32,
    },
    WindGustStarted {
        direction: f32,
        strength: f32,
    },
    CreakWarning {
        pos: Vec2,
        lean_sign: f32,
    },
    Avalanche {
        pivot_pos: Vec2,
        lean_sign: f32,
        blocks_lost: usize,
    },
    DebrisSnowHit {
        pos: Vec2,
        speed: f32,
    },
    GameOver {
        reason: GameOverReason,
        score: u32,
        peak_height: f32,
        loaded_count: u32,
    },
}

/// Unit up vector for our lean convention (`lean > 0` leans right / `+X`).
#[inline]
pub fn lean_up(lean: f32) -> Vec2 {
    Vec2::new(lean.sin(), lean.cos())
}

/// Unit right vector perpendicular to `lean_up(lean)`.
#[inline]
pub fn lean_right(lean: f32) -> Vec2 {
    Vec2::new(lean.cos(), -lean.sin())
}

pub struct SleighSim {
    pub mode: ShiftMode,
    pub phase: Phase,
    pub game_over_reason: Option<GameOverReason>,
    pub time: f32,
    pub collapse_timer: f32,
    /// Real-time slow-mo multiplier (`1.0` normal, `0.34` during initial avalanche drama).
    pub time_scale: f32,

    // Score & progression
    pub score: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub loaded_count: u32,
    pub misses: u32,
    pub peak_height: f32,
    pub highest_zone: usize,

    // Sleigh spring-damper suspension
    pub sleigh_lean: f32,
    pub sleigh_lean_vel: f32,
    pub sleigh_sink: f32,
    pub sleigh_sink_vel: f32,
    /// Reindeer startled bolt offset (`+X`) during avalanche!
    pub reindeer_bolt_x: f32,
    pub reindeer_panic: f32,

    // Tower elastic sway & stability
    pub tower_flex: f32,
    pub tower_flex_vel: f32,
    pub stack: Vec<StackedBlock>,
    pub max_stress: f32,
    pub stress_lean_sign: f32,
    pub critical_joint: Option<usize>,
    overstress_timer: f32,
    creak_cooldown: f32,

    // Candy-cane crane & hanging cargo
    pub crane_anchor: Vec2,
    pub swing_phase: f32,
    pub swing_angle: f32,
    pub swing_ang_vel: f32,
    pub hanging: Option<(CargoKind, u8)>,
    pub next_preview: (CargoKind, u8),
    pub active_drop: Option<ActiveDrop>,
    spawn_delay: f32,

    // Wind system
    pub wind_phase: WindPhase,
    pub wind_current: f32,
    pub wind_target: f32,
    wind_timer: f32,
    wind_duration: f32,

    // Free-falling missed gifts & collapsed tower avalanche pieces
    pub debris: Vec<DebrisBody>,

    rng: Rng,
    events: Vec<SimEvent>,
}

impl SleighSim {
    pub fn new(mode: ShiftMode, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let first = pick_next_cargo(&mut rng, 0, mode, None);
        let second = pick_next_cargo(&mut rng, 1, mode, Some(first.0));

        let mut sim = Self {
            mode,
            phase: Phase::Playing,
            game_over_reason: None,
            time: 0.0,
            collapse_timer: 0.0,
            time_scale: 1.0,
            score: 0,
            streak: 0,
            best_streak: 0,
            loaded_count: 0,
            misses: 0,
            peak_height: 0.0,
            highest_zone: 0,
            sleigh_lean: 0.0,
            sleigh_lean_vel: 0.0,
            sleigh_sink: 0.0,
            sleigh_sink_vel: 0.0,
            reindeer_bolt_x: 0.0,
            reindeer_panic: 0.0,
            tower_flex: 0.0,
            tower_flex_vel: 0.0,
            stack: Vec::new(),
            max_stress: 0.0,
            stress_lean_sign: 0.0,
            critical_joint: None,
            overstress_timer: 0.0,
            creak_cooldown: 0.0,
            crane_anchor: Vec2::new(0.0, SLEIGH_BED_Y + CRANE_PIVOT_CLEARANCE),
            swing_phase: 0.35,
            swing_angle: 0.0,
            swing_ang_vel: 0.0,
            hanging: Some(first),
            next_preview: second,
            active_drop: None,
            spawn_delay: 0.0,
            wind_phase: WindPhase::Calm,
            wind_current: 0.0,
            wind_target: 0.0,
            wind_timer: 3.5,
            wind_duration: 3.5,
            debris: Vec::new(),
            rng,
            events: Vec::new(),
        };
        sim.update_crane_pendulum(0.0);
        sim
    }

    pub fn drain_events(&mut self) -> Vec<SimEvent> {
        std::mem::take(&mut self.events)
    }

    /// World position of the sleigh runner pivot.
    pub fn sleigh_pivot(&self) -> Vec2 {
        Vec2::new(0.0, SLEIGH_PIVOT_Y - self.sleigh_sink)
    }

    /// World position of the center of the sleigh's cargo bed top surface.
    pub fn sleigh_bed_top(&self) -> Vec2 {
        self.sleigh_pivot() + lean_up(self.sleigh_lean) * (SLEIGH_BED_Y - SLEIGH_PIVOT_Y)
    }

    /// Current top landing target: `(world_top_pos, surface_angle, surface_width)`.
    pub fn top_target(&self) -> (Vec2, f32, f32) {
        if let Some(top) = self.stack.last() {
            (top.top_pos, top.world_angle, top.width())
        } else {
            (self.sleigh_bed_top(), self.sleigh_lean, SLEIGH_BED_WIDTH)
        }
    }

    /// Current stack height in meters above the sleigh cargo bed.
    pub fn stack_height(&self) -> f32 {
        if let Some(top) = self.stack.last() {
            (top.top_pos.y - SLEIGH_BED_Y).max(0.0)
        } else {
            0.0
        }
    }

    /// Total stacked cargo mass.
    pub fn total_mass(&self) -> f32 {
        self.stack.iter().map(|b| b.kind.spec().mass).sum()
    }

    /// World position and velocity of the currently hanging cargo center on the crane hook.
    pub fn hanging_state(&self) -> Option<(CargoKind, u8, Vec2, Vec2, f32)> {
        let (kind, style) = self.hanging?;
        let spec = kind.spec();
        let hang_len = CRANE_ROPE_LEN + spec.height * 0.5;
        let pos = Vec2::new(
            self.crane_anchor.x + self.swing_angle.sin() * hang_len,
            self.crane_anchor.y - self.swing_angle.cos() * hang_len,
        );
        let vel = Vec2::new(
            self.swing_angle.cos() * self.swing_ang_vel * hang_len,
            self.swing_angle.sin() * self.swing_ang_vel * hang_len,
        );
        // Hanging cargo tilts gently with the rope (sign matches our lean convention).
        Some((kind, style, pos, vel, -self.swing_angle * 0.72))
    }

    /// World position of the crane hook point (top of hanging cargo).
    pub fn hook_pos(&self) -> Vec2 {
        Vec2::new(
            self.crane_anchor.x + self.swing_angle.sin() * CRANE_ROPE_LEN,
            self.crane_anchor.y - self.swing_angle.cos() * CRANE_ROPE_LEN,
        )
    }

    /// True if the player can currently release cargo from the crane.
    pub fn can_release(&self) -> bool {
        self.phase == Phase::Playing && self.hanging.is_some() && self.active_drop.is_none()
    }

    /// Release the currently hanging cargo! Returns `true` if a drop was triggered.
    pub fn release_cargo(&mut self) -> bool {
        if !self.can_release() {
            return false;
        }
        let Some((kind, style, pos, vel, angle)) = self.hanging_state() else {
            return false;
        };
        self.hanging = None;
        // Carry a tactile but readable fraction of the crane's tangential velocity.
        let release_vel = Vec2::new(vel.x * 0.22, vel.y.min(0.0) * 0.15 - 0.6);
        self.active_drop = Some(ActiveDrop {
            kind,
            style,
            pos,
            vel: release_vel,
            angle,
            ang_vel: -self.swing_ang_vel * 0.28,
        });
        self.events.push(SimEvent::CargoReleased { pos, kind });
        true
    }

    /// Predict where the hanging cargo will land if released at this exact instant.
    pub fn predict_drop(&self) -> Option<DropPreview> {
        let (kind, _, mut pos, vel, _) = self.hanging_state()?;
        let spec = kind.spec();
        let (top_pos, _, top_w) = self.top_target();
        let target_center_y = top_pos.y + spec.height * 0.5;
        let mut v = Vec2::new(vel.x * 0.22, vel.y.min(0.0) * 0.15 - 0.6);

        let dt = 1.0 / 60.0;
        let mut points = Vec::with_capacity(14);
        let mut step = 0;
        while pos.y > target_center_y && step < 90 {
            if step % 3 == 0 {
                points.push(pos);
            }
            let wind_acc = self.wind_current * spec.wind_area / spec.mass.max(0.6) * 0.55;
            v.x += wind_acc * dt;
            v.y -= GRAVITY * dt;
            pos += v * dt;
            step += 1;
        }

        let landing = Vec2::new(pos.x, top_pos.y);
        let dx = pos.x - top_pos.x;
        let support_half = top_w * 0.5 * spec.grip;
        let alignment = if dx.abs() <= PERFECT_TOLERANCE {
            DropAlignment::DeadCenter
        } else if dx.abs() > support_half {
            DropAlignment::Miss
        } else if self.max_stress >= 0.45 && dx * self.stress_lean_sign < -0.10 {
            DropAlignment::Counterbalance
        } else if dx.abs() > support_half * 0.72 {
            DropAlignment::Risky
        } else {
            DropAlignment::Safe
        };

        Some(DropPreview {
            points,
            landing,
            alignment,
        })
    }

    /// Advance the simulation by one fixed step `dt` (real seconds).
    pub fn step(&mut self, real_dt: f32) {
        self.time += real_dt;
        self.creak_cooldown = (self.creak_cooldown - real_dt).max(0.0);

        // Slow-motion easing during avalanche collapse
        let dt = match self.phase {
            Phase::Playing => {
                self.time_scale = 1.0;
                real_dt
            }
            Phase::Collapsing => {
                self.collapse_timer += real_dt;
                self.time_scale = if self.collapse_timer < 1.35 {
                    0.34
                } else {
                    (0.34 + (self.collapse_timer - 1.35) * 0.55).min(0.95)
                };
                real_dt * self.time_scale
            }
            Phase::Over => {
                self.time_scale = 1.0;
                real_dt
            }
        };

        self.step_wind(dt);
        self.step_sleigh_and_tower(dt);
        self.recompute_block_transforms();

        if self.phase == Phase::Playing {
            self.update_crane_pendulum(dt);
            self.step_active_drop(dt);

            if self.hanging.is_none() && self.active_drop.is_none() {
                self.spawn_delay -= dt;
                if self.spawn_delay <= 0.0 {
                    self.spawn_next_hanging();
                }
            }

            self.evaluate_stability(dt);
        } else if self.phase == Phase::Collapsing {
            self.reindeer_panic = (self.reindeer_panic + real_dt * 1.4).min(1.0);
            self.reindeer_bolt_x = (self.reindeer_bolt_x + dt * 2.2).min(1.75);
            if self.collapse_timer >= 2.85 {
                self.finish_game(GameOverReason::Avalanche);
            }
        }

        self.step_debris(dt);
    }

    fn spawn_next_hanging(&mut self) {
        let prev = self.next_preview.0;
        self.hanging = Some(self.next_preview);
        self.next_preview = pick_next_cargo(
            &mut self.rng,
            self.stack.len() + 1,
            self.mode,
            Some(prev),
        );
    }

    fn step_wind(&mut self, dt: f32) {
        // Keep the first two drops calm so players get an immediate rhythm.
        if self.stack.len() < 2 || self.phase != Phase::Playing {
            self.wind_current += (0.0 - self.wind_current) * (dt * 2.5).min(1.0);
            if self.phase != Phase::Playing {
                self.wind_phase = WindPhase::Calm;
            }
            return;
        }

        self.wind_timer -= dt;
        let height_factor = (1.0 + self.stack_height() * 0.045).min(2.15);

        match self.wind_phase {
            WindPhase::Calm => {
                self.wind_current += (0.0 - self.wind_current) * (dt * 2.2).min(1.0);
                if self.wind_timer <= 0.0 {
                    let dir = if self.rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
                    let base = self.rng.range_f32(1.4, 2.75) * self.mode.wind_scale() * height_factor;
                    self.wind_target = dir * base.min(5.6);
                    self.wind_phase = WindPhase::Warning;
                    self.wind_duration = 1.85;
                    self.wind_timer = self.wind_duration;
                    self.events.push(SimEvent::WindWarning {
                        direction: dir,
                        strength: self.wind_target.abs(),
                    });
                }
            }
            WindPhase::Warning => {
                // Subtle pre-gust breeze to visually sway snow & hanging cargo
                let pre = self.wind_target * 0.16;
                self.wind_current += (pre - self.wind_current) * (dt * 2.5).min(1.0);
                if self.wind_timer <= 0.0 {
                    self.wind_phase = WindPhase::Gusting;
                    self.wind_duration = self.rng.range_f32(3.1, 4.4);
                    self.wind_timer = self.wind_duration;
                    self.events.push(SimEvent::WindGustStarted {
                        direction: self.wind_target.signum(),
                        strength: self.wind_target.abs(),
                    });
                }
            }
            WindPhase::Gusting => {
                let progress = (1.0 - self.wind_timer / self.wind_duration.max(0.01)).clamp(0.0, 1.0);
                let envelope = (progress * std::f32::consts::PI).sin().powf(0.65);
                let target = self.wind_target * envelope;
                self.wind_current += (target - self.wind_current) * (dt * 5.0).min(1.0);
                if self.wind_timer <= 0.0 {
                    self.wind_phase = WindPhase::Calm;
                    let calm_base = match self.mode {
                        ShiftMode::CalmShift => self.rng.range_f32(4.8, 7.2),
                        ShiftMode::BlizzardRush => self.rng.range_f32(2.6, 4.2),
                        ShiftMode::FruitcakeExpress => self.rng.range_f32(3.8, 5.8),
                    };
                    self.wind_duration = calm_base;
                    self.wind_timer = calm_base;
                    self.wind_target = 0.0;
                }
            }
        }
    }

    fn update_crane_pendulum(&mut self, dt: f32) {
        let (top_pos, _, _) = self.top_target();
        let target_anchor = Vec2::new(
            (top_pos.x * 0.65).clamp(-2.8, 2.8),
            top_pos.y + CRANE_PIVOT_CLEARANCE,
        );
        let follow = (dt * 3.8).min(1.0);
        self.crane_anchor = self.crane_anchor.lerp(target_anchor, follow);

        let n = self.stack.len() as f32;
        let freq = (1.58 + (n * 0.048).min(0.95)) * self.mode.swing_speed_scale();
        let amp = (0.48 + (n * 0.015).min(0.24)).min(0.74);

        self.swing_phase += freq * dt;
        let wind_bias = (self.wind_current * 0.025).clamp(-0.14, 0.14);
        let prev_angle = self.swing_angle;
        self.swing_angle = amp * self.swing_phase.sin() + wind_bias;
        if dt > 1e-5 {
            self.swing_ang_vel = (self.swing_angle - prev_angle) / dt;
        } else {
            self.swing_ang_vel = amp * freq * self.swing_phase.cos();
        }
    }

    fn step_sleigh_and_tower(&mut self, dt: f32) {
        let total_mass = self.total_mass();
        let height = self.stack_height();

        // Resting vertical compression into snow increases smoothly with total cargo weight.
        let rest_sink = (total_mass * 0.012).min(0.24);
        let sink_acc = -66.0 * (self.sleigh_sink - rest_sink) - 10.5 * self.sleigh_sink_vel;
        self.sleigh_sink_vel += sink_acc * dt;
        self.sleigh_sink = (self.sleigh_sink + self.sleigh_sink_vel * dt).clamp(-0.14, 0.44);

        // Compute static cumulative cargo CoM offset and wind sail around sleigh center.
        // Using undeformed cumulative eccentricity prevents artificial inverted-pendulum buckling
        // on tall well-centered towers while preserving true tipping on lopsided stacks.
        let mut static_x_acc = 0.0_f32;
        let mut static_weighted_x = 0.0_f32;
        let mut total_wind_area = 0.0_f32;
        for b in &self.stack {
            static_x_acc += b.local_x;
            let spec = b.kind.spec();
            static_weighted_x += static_x_acc * spec.mass;
            total_wind_area += spec.wind_area;
        }
        let avg_sail = total_wind_area / total_mass.max(1.0);
        let avg_static_x = static_weighted_x / total_mass.max(1.0);

        // Sleigh runner torsional spring-damper (gently softens with height, always strictly positive)
        let sleigh_inertia = 2.8 + total_mass * 0.42 + height * 0.14;
        let k_lean = 38.0 / (1.0 + height * 0.025);
        let c_lean = 7.2;
        let grav_torque = (static_weighted_x * 2.1).clamp(-15.0, 15.0);
        let wind_torque = self.wind_current * avg_sail * (0.38 + height * 0.012).min(0.75);
        let lean_acc =
            (grav_torque + wind_torque - k_lean * self.sleigh_lean - c_lean * self.sleigh_lean_vel)
                / sleigh_inertia;
        self.sleigh_lean_vel += lean_acc * dt;
        self.sleigh_lean = (self.sleigh_lean + self.sleigh_lean_vel * dt).clamp(-0.46, 0.46);

        // Elastic tower cantilever sway
        let flex_k = 28.0 / (1.0 + height * 0.045);
        let flex_c = 5.0;
        let flex_drive = self.wind_current * avg_sail * 0.18 + avg_static_x * 0.65;
        let flex_acc = flex_drive - flex_k * self.tower_flex - flex_c * self.tower_flex_vel;
        self.tower_flex_vel += flex_acc * dt;
        self.tower_flex = (self.tower_flex + self.tower_flex_vel * dt).clamp(-0.34, 0.34);

        // Per-block landing squish spring
        for b in &mut self.stack {
            let acc = -165.0 * b.squish - 15.0 * b.squish_vel;
            b.squish_vel += acc * dt;
            b.squish = (b.squish + b.squish_vel * dt).clamp(-0.32, 0.20);
        }
    }

    pub fn recompute_block_transforms(&mut self) {
        let mut surf_pos = self.sleigh_bed_top();
        let mut surf_angle = self.sleigh_lean;
        let mut height_acc = 0.0_f32;

        for b in &mut self.stack {
            let h = b.height() * (1.0 + b.squish * 0.35);
            let bend_t = ((height_acc + h * 0.5) / 6.5).clamp(0.0, 2.6);
            let block_angle = self.sleigh_lean + self.tower_flex * bend_t.powf(1.12);
            let base = surf_pos + lean_right(surf_angle) * b.local_x;
            let up = lean_up(block_angle);
            b.world_pos = base + up * (h * 0.5);
            b.top_pos = base + up * h;
            b.world_angle = block_angle;

            surf_pos = b.top_pos;
            surf_angle = block_angle;
            height_acc += h;
        }
    }

    fn step_active_drop(&mut self, dt: f32) {
        let Some(mut drop) = self.active_drop.take() else {
            return;
        };
        let spec = drop.kind.spec();

        let wind_acc = self.wind_current * spec.wind_area / spec.mass.max(0.6) * 0.55;
        drop.vel.x += wind_acc * dt;
        drop.vel.y -= GRAVITY * dt;
        drop.pos += drop.vel * dt;
        drop.angle += drop.ang_vel * dt;
        // Gently self-level while falling so silhouettes read cleanly.
        drop.angle *= 1.0 - (dt * 1.4).min(0.2);

        let (top_pos, top_angle, top_w) = self.top_target();
        let drop_bottom_y = drop.pos.y - spec.height * 0.5;

        // Check landing plane intersection while moving downward
        if drop.vel.y < 0.0 && drop_bottom_y <= top_pos.y + 0.06 && drop.pos.y >= top_pos.y - 0.35 {
            let rel = drop.pos - top_pos;
            let dx = rel.dot(lean_right(top_angle));
            let support_half = top_w * 0.5 * spec.grip;
            let glance_limit = top_w * 0.5 + spec.width * 0.42;

            if dx.abs() <= support_half {
                // Landed on the stack!
                self.land_cargo(drop, dx);
                return;
            } else if dx.abs() <= glance_limit {
                // Glanced off the corner of the top block — dramatic bounce & spin!
                let dir = if dx >= 0.0 { 1.0 } else { -1.0 };
                let kick = dir * spec.mass * 0.045;
                self.tower_flex_vel += kick;
                self.sleigh_lean_vel += kick * 0.6;
                self.events.push(SimEvent::EdgeGlance {
                    pos: Vec2::new(top_pos.x + dir * top_w * 0.5, top_pos.y),
                });
                let z_dir = if self.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
                self.debris.push(DebrisBody {
                    kind: drop.kind,
                    style: drop.style,
                    pos: drop.pos,
                    vel: Vec2::new(dir * 3.8 + drop.vel.x * 0.4, 3.2),
                    angle: drop.angle,
                    ang_vel: dir * 6.5,
                    z_offset: z_dir * 0.25,
                    z_vel: z_dir * self.rng.range_f32(2.6, 3.8),
                    settled: false,
                    hit_santa_hat: false,
                    from_avalanche: false,
                });
                self.record_miss(drop.pos, true);
                return;
            }
        }

        // Missed completely past the top block — convert to falling debris once below top_pos.y - 0.5
        if drop.pos.y < top_pos.y - 0.45 || drop_bottom_y <= SNOW_Y {
            let z_dir = if self.rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
            self.debris.push(DebrisBody {
                kind: drop.kind,
                style: drop.style,
                pos: drop.pos,
                vel: drop.vel,
                angle: drop.angle,
                ang_vel: drop.ang_vel + if drop.vel.x >= 0.0 { 2.5 } else { -2.5 },
                z_offset: z_dir * 0.35,
                z_vel: z_dir * self.rng.range_f32(2.8, 4.2),
                settled: false,
                hit_santa_hat: false,
                from_avalanche: false,
            });
            self.record_miss(drop.pos, false);
            return;
        }

        self.active_drop = Some(drop);
    }

    fn land_cargo(&mut self, drop: ActiveDrop, dx: f32) {
        let spec = drop.kind.spec();
        let prev_stress = self.max_stress;
        let prev_lean_sign = self.stress_lean_sign;

        let perfect = dx.abs() <= PERFECT_TOLERANCE;
        let local_x = if perfect { dx * 0.35 } else { dx };

        self.stack.push(StackedBlock {
            kind: drop.kind,
            style: drop.style,
            local_x,
            world_pos: drop.pos,
            world_angle: 0.0,
            top_pos: drop.pos + Vec2::Y * (spec.height * 0.5),
            squish: if spec.bouncy { -0.24 } else { -0.15 },
            squish_vel: 0.0,
            joint_stress: 0.0,
        });

        // Physical landing impulse on sleigh suspension & tower flex
        self.sleigh_sink_vel += 0.85 + spec.mass * 0.58;
        let sleigh_arm = drop.pos.x - self.sleigh_pivot().x;
        self.sleigh_lean_vel += (sleigh_arm * spec.mass * 0.085).clamp(-0.9, 0.9);
        self.tower_flex_vel += (local_x * spec.mass * 0.08).clamp(-0.8, 0.8);

        if perfect {
            self.streak += 1;
            if self.streak > self.best_streak {
                self.best_streak = self.streak;
            }
            // Precision drops actively calm the tower wobble!
            self.tower_flex_vel *= 0.42;
            self.sleigh_lean_vel *= 0.55;
            self.tower_flex *= 0.78;
        } else {
            self.streak = 0;
        }

        // Propagate a subtle compressive ripple down the top 3 blocks
        let len = self.stack.len();
        for i in len.saturating_sub(4)..len.saturating_sub(1) {
            let depth = (len - 1 - i) as f32;
            self.stack[i].squish -= 0.07 * spec.mass.min(2.5) / depth;
        }

        self.recompute_block_transforms();
        let new_stress = self.compute_joint_stresses().0;
        let clutch_save = prev_stress >= 0.62
            && dx * prev_lean_sign < -0.10
            && (prev_stress - new_stress) >= 0.11;

        self.loaded_count += 1;
        let height_now = self.stack_height();
        if height_now > self.peak_height {
            self.peak_height = height_now;
        }

        // Scoring: cargo value * streak multiplier * altitude bonus * mode multiplier
        let streak_mult = 1.0 + (self.streak.min(8) as f32) * 0.25;
        let alt_mult = 1.0 + (height_now * 0.035);
        let mut pts = (spec.points as f32 * streak_mult * alt_mult * self.mode.score_mult()).round() as u32;
        if perfect {
            pts += 60 * self.streak.min(6);
        }
        if clutch_save {
            pts += 180;
        }
        self.score += pts;

        let land_pos = self.stack.last().map(|b| b.world_pos).unwrap_or(drop.pos);
        self.events.push(SimEvent::CargoLanded {
            pos: land_pos,
            kind: drop.kind,
            points: pts,
            perfect,
            clutch_save,
            streak: self.streak,
            offset_x: dx,
        });

        let (zone_idx, zone_name, _) = altitude_zone(height_now);
        if zone_idx > self.highest_zone {
            self.highest_zone = zone_idx;
            self.events.push(SimEvent::ZoneReached {
                zone_index: zone_idx,
                zone_name,
                height_m: height_now,
            });
        }

        self.spawn_delay = 0.22;
    }

    fn record_miss(&mut self, pos: Vec2, glanced: bool) {
        self.streak = 0;
        self.misses += 1;
        self.events.push(SimEvent::CargoMissed {
            pos,
            misses: self.misses,
            glanced,
        });
        if self.misses >= MAX_MISSES {
            self.finish_game(GameOverReason::TooManyDrops);
        } else {
            self.spawn_delay = 0.42;
        }
    }

    /// Computes `(max_stress, lean_sign, critical_joint)` across every layer `0..stack.len()`
    /// and stores each joint's stress on `stack[k].joint_stress`.
    fn compute_joint_stresses(&mut self) -> (f32, f32, Option<usize>) {
        if self.stack.is_empty() {
            self.max_stress = 0.0;
            self.stress_lean_sign = 0.0;
            self.critical_joint = None;
            return (0.0, 0.0, None);
        }

        let sleigh_bed = self.sleigh_bed_top();
        let mut max_stress = 0.0_f32;
        let mut max_sign = 0.0_f32;
        let mut crit = None;

        for k in 0..self.stack.len() {
            let (sup_pos, sup_angle, sup_w) = if k == 0 {
                (sleigh_bed, self.sleigh_lean, SLEIGH_BED_WIDTH)
            } else {
                let prev = &self.stack[k - 1];
                (prev.top_pos, prev.world_angle, prev.width())
            };

            let mut m_sum = 0.0_f32;
            let mut com_x_sum = 0.0_f32;
            let mut com_y_sum = 0.0_f32;
            let mut area_sum = 0.0_f32;
            for b in &self.stack[k..] {
                let sp = b.kind.spec();
                m_sum += sp.mass;
                com_x_sum += b.world_pos.x * sp.mass;
                com_y_sum += b.world_pos.y * sp.mass;
                area_sum += sp.wind_area;
            }

            let com_x = com_x_sum / m_sum.max(0.001);
            let com_y = com_y_sum / m_sum.max(0.001);
            let avg_sail = area_sum / m_sum.max(0.5);
            let lever_y = (com_y - sup_pos.y).max(0.3).min(4.5);
            let wind_shift = self.wind_current * avg_sail * lever_y * 0.012;
            let eff_dx = (com_x - sup_pos.x) + wind_shift;
            let grip = self.stack[k].kind.spec().grip;
            let avail_half = (sup_w * 0.5) * sup_angle.cos().max(0.55) * grip;
            let stress = eff_dx.abs() / avail_half.max(0.2);

            self.stack[k].joint_stress = stress;
            if stress > max_stress {
                max_stress = stress;
                max_sign = if eff_dx >= 0.0 { 1.0 } else { -1.0 };
                crit = Some(k);
            }
        }

        self.max_stress = max_stress;
        self.stress_lean_sign = max_sign;
        self.critical_joint = crit;
        (max_stress, max_sign, crit)
    }

    fn evaluate_stability(&mut self, dt: f32) {
        let (max_stress, lean_sign, crit) = self.compute_joint_stresses();

        if max_stress >= 0.72 && max_stress < 1.0 && self.creak_cooldown <= 0.0 {
            if let Some(k) = crit {
                self.creak_cooldown = 1.45;
                self.events.push(SimEvent::CreakWarning {
                    pos: self.stack[k].world_pos,
                    lean_sign,
                });
            }
        }

        if max_stress >= 1.0 {
            self.overstress_timer += dt;
            if self.overstress_timer >= 0.07 || max_stress >= 1.22 {
                let pivot_k = crit.unwrap_or(0);
                self.trigger_avalanche(pivot_k, lean_sign);
            }
        } else {
            self.overstress_timer = (self.overstress_timer - dt * 2.5).max(0.0);
        }
    }

    fn trigger_avalanche(&mut self, pivot_k: usize, lean_sign: f32) {
        let pivot_pos = self
            .stack
            .get(pivot_k)
            .map(|b| b.world_pos)
            .unwrap_or_else(|| self.sleigh_bed_top());

        // Kick the sleigh violently in the collapse direction, then release every stacked block
        // into full slow-motion tumbling physics!
        self.sleigh_lean_vel += lean_sign * 2.1;
        self.sleigh_sink_vel -= 1.2;

        let blocks = std::mem::take(&mut self.stack);
        let lost_count = blocks.len();
        for (i, b) in blocks.into_iter().enumerate() {
            let above = (i as isize - pivot_k as isize).max(0) as f32;
            let height_above = (b.world_pos.y - pivot_pos.y).max(0.2);
            let dir = if i >= pivot_k {
                lean_sign
            } else {
                // Lower blocks get jarred outward in a chain reaction
                if self.rng.next_f32() < 0.7 {
                    lean_sign
                } else {
                    -lean_sign
                }
            };
            let lateral = dir * (1.8 + height_above * 0.42 + self.rng.range_f32(0.0, 1.3));
            let upward = 0.8 + (above * 0.22).min(2.4) + self.rng.range_f32(0.0, 0.9);
            let z_dir = if i % 2 == 0 { 1.0 } else { -1.0 };
            self.debris.push(DebrisBody {
                kind: b.kind,
                style: b.style,
                pos: b.world_pos,
                vel: Vec2::new(lateral, upward),
                angle: b.world_angle,
                ang_vel: dir * self.rng.range_f32(2.4, 6.2),
                z_offset: z_dir * self.rng.range_f32(0.25, 0.65),
                z_vel: z_dir * self.rng.range_f32(1.8, 3.4),
                settled: false,
                hit_santa_hat: false,
                from_avalanche: true,
            });
        }

        // If a cargo piece was still falling, drop it into debris too.
        if let Some(d) = self.active_drop.take() {
            self.debris.push(DebrisBody {
                kind: d.kind,
                style: d.style,
                pos: d.pos,
                vel: d.vel,
                angle: d.angle,
                ang_vel: d.ang_vel,
                z_offset: 0.35,
                z_vel: 2.2,
                settled: false,
                hit_santa_hat: false,
                from_avalanche: true,
            });
        }
        self.hanging = None;
        self.max_stress = 0.0;
        self.critical_joint = None;
        self.phase = Phase::Collapsing;
        self.collapse_timer = 0.0;
        self.time_scale = 0.34;

        self.events.push(SimEvent::Avalanche {
            pivot_pos,
            lean_sign,
            blocks_lost: lost_count,
        });
    }

    fn finish_game(&mut self, reason: GameOverReason) {
        if self.phase == Phase::Over {
            return;
        }
        self.phase = Phase::Over;
        self.game_over_reason = Some(reason);
        self.hanging = None;
        self.events.push(SimEvent::GameOver {
            reason,
            score: self.score,
            peak_height: self.peak_height,
            loaded_count: self.loaded_count,
        });
    }

    fn step_debris(&mut self, dt: f32) {
        for body in &mut self.debris {
            if body.settled {
                continue;
            }
            body.vel.y -= GRAVITY * dt;
            body.pos += body.vel * dt;
            body.angle += body.ang_vel * dt;
            body.z_offset = (body.z_offset + body.z_vel * dt).clamp(-3.2, 2.8);

            // Hilarious Santa-hat bonk when a missed gift tumbles right onto the cockpit!
            if !body.hit_santa_hat
                && body.pos.x > 1.55
                && body.pos.x < 2.85
                && body.pos.y > 1.45
                && body.pos.y < 2.55
                && body.vel.y < 0.0
            {
                body.hit_santa_hat = true;
                body.vel.y = body.vel.y.abs() * 0.45 + 3.2;
                body.vel.x = body.vel.x.abs() * 0.5 + 2.6;
                body.z_vel = if body.z_offset >= 0.0 { 3.4 } else { -3.4 };
                body.ang_vel = 7.0;
                self.events.push(SimEvent::SantaHatBonk { pos: body.pos });
            }

            // Ground snow collision
            let spec = body.kind.spec();
            let half_h = (spec.height * 0.5 * body.angle.cos().abs()
                + spec.width * 0.5 * body.angle.sin().abs())
            .max(0.32);

            if body.pos.y - half_h <= SNOW_Y {
                let impact = -body.vel.y;
                body.pos.y = SNOW_Y + half_h;
                // Keep resting fallen cargo clear of the sleigh/reindeer lane (`|z| < 1.55`)
                if body.pos.x > -2.6 && body.pos.x < 7.4 && body.z_offset.abs() < 1.65 {
                    let sgn = if body.z_offset >= 0.0 { 1.0 } else { -1.0 };
                    body.z_offset = sgn * 1.65;
                    body.z_vel = sgn * 1.2;
                }
                if impact > 2.2 {
                    self.events.push(SimEvent::DebrisSnowHit {
                        pos: Vec2::new(body.pos.x, SNOW_Y),
                        speed: impact,
                    });
                }
                let bounce = if spec.bouncy { 0.42 } else { 0.24 };
                body.vel.y = impact * bounce;
                body.vel.x *= 0.68;
                body.z_vel *= 0.65;
                body.ang_vel *= 0.58;

                if body.vel.length() < 0.45 && body.ang_vel.abs() < 0.6 && body.z_vel.abs() < 0.45 {
                    body.vel = Vec2::ZERO;
                    body.z_vel = 0.0;
                    body.ang_vel = 0.0;
                    body.settled = true;
                }
            }
        }

        // Keep memory bounded if many misses happen in a long game
        if self.debris.len() > 64 {
            let excess = self.debris.len() - 64;
            self.debris.drain(0..excess);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step_for(sim: &mut SleighSim, seconds: f32) {
        let dt = 1.0 / 120.0;
        let steps = (seconds / dt).round() as usize;
        for _ in 0..steps {
            sim.step(dt);
        }
    }

    fn force_centered_drop(sim: &mut SleighSim, kind: CargoKind, offset_x: f32) {
        let (top_pos, _, _) = sim.top_target();
        let spec = kind.spec();
        sim.hanging = None;
        sim.active_drop = Some(ActiveDrop {
            kind,
            style: 0,
            pos: Vec2::new(top_pos.x + offset_x, top_pos.y + spec.height * 0.5 + 0.5),
            vel: Vec2::new(0.0, -4.0),
            angle: 0.0,
            ang_vel: 0.0,
        });
        step_for(sim, 0.35);
    }

    #[test]
    fn dead_center_drops_stack_cleanly_and_build_streak() {
        let mut sim = SleighSim::new(ShiftMode::CalmShift, 42);
        for _ in 0..5 {
            force_centered_drop(&mut sim, CargoKind::GiftBox, 0.0);
        }
        assert_eq!(sim.phase, Phase::Playing);
        assert_eq!(sim.stack.len(), 5);
        assert_eq!(sim.streak, 5);
        assert!(sim.stack_height() > 4.5);
        assert!(sim.max_stress < 0.15, "centered stack stress={}", sim.max_stress);
        assert!(sim.score > 600);
    }

    #[test]
    fn heavy_off_center_fruitcakes_lean_and_trigger_slow_mo_avalanche() {
        let mut sim = SleighSim::new(ShiftMode::CalmShift, 99);
        // Base box centered
        force_centered_drop(&mut sim, CargoKind::LongParcel, 0.0);
        assert_eq!(sim.phase, Phase::Playing);

        // Stack heavy fruitcakes aggressively to the right edge until it tips!
        for _ in 0..6 {
            if sim.phase != Phase::Playing {
                break;
            }
            force_centered_drop(&mut sim, CargoKind::Fruitcake, 0.52);
            step_for(&mut sim, 0.25);
        }

        assert!(
            matches!(sim.phase, Phase::Collapsing | Phase::Over),
            "expected avalanche collapse, got {:?} (stress={}, lean={})",
            sim.phase,
            sim.max_stress,
            sim.sleigh_lean
        );
        assert!(sim.stack.is_empty());
        assert!(!sim.debris.is_empty());
        if sim.phase == Phase::Collapsing {
            assert!(sim.time_scale < 0.6, "collapse should run in slow motion");
        }

        // Advance until collapse finishes cleanly into GameOver
        step_for(&mut sim, 3.5);
        assert_eq!(sim.phase, Phase::Over);
        assert_eq!(sim.game_over_reason, Some(GameOverReason::Avalanche));
    }

    #[test]
    fn counterbalance_fruitcake_reduces_stress_and_triggers_clutch_save() {
        let mut sim = SleighSim::new(ShiftMode::CalmShift, 7);
        // Centered base GiftBox, then a precarious off-center GiftBox to the right
        force_centered_drop(&mut sim, CargoKind::GiftBox, 0.0);
        force_centered_drop(&mut sim, CargoKind::GiftBox, 0.54);
        step_for(&mut sim, 0.25);

        let stress_before = sim.max_stress;
        assert!(
            stress_before >= 0.65,
            "expected precarious rightward stress, got {stress_before}"
        );
        assert!(sim.stress_lean_sign > 0.0);

        // Drop a heavy fruitcake on the LEFT side of the top box to pull the CoM back!
        sim.drain_events();
        force_centered_drop(&mut sim, CargoKind::Fruitcake, -0.42);
        let events = sim.drain_events();
        step_for(&mut sim, 0.25);

        assert_eq!(sim.phase, Phase::Playing);
        assert!(
            sim.max_stress < stress_before - 0.12,
            "counterbalance should sharply reduce stress: before={stress_before}, after={}",
            sim.max_stress
        );
        assert!(
            events.iter().any(|e| matches!(
                e,
                SimEvent::CargoLanded {
                    clutch_save: true,
                    ..
                }
            )),
            "expected ClutchSave event on counterbalance landing, got {events:?}"
        );
    }

    #[test]
    fn skilled_tall_stack_climbs_cleanly_to_cloud_deck() {
        let mut sim = SleighSim::new(ShiftMode::CalmShift, 2026);
        let kinds = [
            CargoKind::LongParcel,
            CargoKind::GingerbreadHouse,
            CargoKind::GiftBox,
            CargoKind::Snowman,
            CargoKind::PineTree,
        ];
        for i in 0..14 {
            let offset = if i % 2 == 0 { 0.09 } else { -0.09 };
            force_centered_drop(&mut sim, kinds[i % kinds.len()], offset);
        }
        assert_eq!(sim.phase, Phase::Playing);
        assert_eq!(sim.stack.len(), 14);
        assert!(
            sim.stack_height() >= 13.0,
            "expected to reach Cloud Deck (13m+), got {}",
            sim.stack_height()
        );
    }

    #[test]
    fn three_missed_drops_end_the_shift() {
        let mut sim = SleighSim::new(ShiftMode::CalmShift, 123);
        for _ in 0..MAX_MISSES {
            sim.hanging = None;
            sim.active_drop = Some(ActiveDrop {
                kind: CargoKind::GiftBox,
                style: 0,
                pos: Vec2::new(-5.0, 4.0),
                vel: Vec2::new(0.0, -6.0),
                angle: 0.0,
                ang_vel: 0.0,
            });
            step_for(&mut sim, 0.9);
        }
        assert_eq!(sim.misses, MAX_MISSES);
        assert_eq!(sim.phase, Phase::Over);
        assert_eq!(sim.game_over_reason, Some(GameOverReason::TooManyDrops));
    }

    #[test]
    fn crane_release_and_drop_preview_work() {
        let mut sim = SleighSim::new(ShiftMode::BlizzardRush, 555);
        assert!(sim.can_release());
        let preview = sim.predict_drop().expect("preview while hanging");
        assert!(!preview.points.is_empty());
        assert!(sim.release_cargo());
        assert!(!sim.can_release());
        assert!(sim.active_drop.is_some());
        let events = sim.drain_events();
        assert!(events.iter().any(|e| matches!(e, SimEvent::CargoReleased { .. })));
    }
}
