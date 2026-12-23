use engine::sim::Rng;
use glam::{Vec2, Vec3};

use crate::forts::{BlockMaterial, BlockSpec, ElfKind, FortId};

pub const GRAVITY: f32 = 12.4;
pub const CATAPULT_PIVOT: Vec2 = Vec2::new(-10.8, 0.95);
pub const LAUNCH_ORIGIN: Vec2 = Vec2::new(-10.2, 2.35);

pub const SNOWBALL_RADIUS: f32 = 0.42;
pub const SNOWBALL_MASS: f32 = 6.2;
pub const BOMB_RADIUS: f32 = 0.37;
pub const BOMB_MASS: f32 = 4.4;

/// 2D capsule rigid-body elf dimensions aligned to the 3D elf mesh (boots at y=0, head top at y=0.74).
pub const ELF_RADIUS: f32 = 0.175;
pub const ELF_COM_Y: f32 = 0.34;
pub const ELF_FOOT_LOCAL_Y: f32 = -0.165;
pub const ELF_HEAD_LOCAL_Y: f32 = 0.225;
pub const ELF_MASS: f32 = 1.35;
pub const ELF_INV_MASS: f32 = 1.0 / ELF_MASS;
pub const ELF_INERTIA: f32 = 0.056;
pub const ELF_INV_INERTIA: f32 = 1.0 / ELF_INERTIA;

const MAX_ACTIVE_BLOCKS: usize = 96;
const GROUND_STATIC_FRICTION: f32 = 0.68;
const GROUND_DYNAMIC_FRICTION: f32 = 0.54;
const SUBSTEPS: usize = 3;
const VELOCITY_ITERATIONS: usize = 8;
const POSITION_ITERATIONS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmmoKind {
    Snowball,
    OrnamentBomb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaunchCommand {
    pub angle_rad: f32,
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
    CatapultFired { ammo: AmmoKind },
    BlockImpact { pos: Vec2, intensity: f32, material: BlockMaterial },
    BlockBroken { pos: Vec2, material: BlockMaterial, fractured: bool },
    KegPrimed { pos: Vec2 },
    Explosion { pos: Vec2, radius: f32 },
    HelmetPopped { elf_id: usize, pos: Vec2 },
    ElfWobbled { elf_id: usize, pos: Vec2 },
    ElfKnocked { elf_id: usize, pos: Vec2 },
    Victory { bonus: u32 },
    OutOfAmmo,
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
    pub active: bool,
    pub impacted: bool,
    pub age: f32,
}

impl Projectile {
    fn from_launch(cmd: LaunchCommand) -> Self {
        let power = cmd.power.clamp(0.0, 1.0);
        // Wide dynamic launch speed range so close forts (~16m) use low-mid power
        // and extreme long-range keeps (~34m into headwind) demand full catapult tension!
        let speed = 10.4 + power * 15.0;
        let dir = Vec2::new(cmd.angle_rad.cos(), cmd.angle_rad.sin());
        let (radius, mass) = match cmd.ammo {
            AmmoKind::Snowball => (SNOWBALL_RADIUS, SNOWBALL_MASS),
            AmmoKind::OrnamentBomb => (BOMB_RADIUS, BOMB_MASS),
        };
        let inertia = 0.5 * mass * radius * radius;
        Self {
            pos: LAUNCH_ORIGIN,
            vel: dir * speed,
            angle: 0.0,
            ang_vel: -4.8 - power * 5.6,
            radius,
            base_radius: radius,
            mass,
            base_mass: mass,
            inv_mass: 1.0 / mass,
            inv_inertia: 1.0 / inertia.max(0.02),
            ammo: cmd.ammo,
            active: true,
            impacted: false,
            age: 0.0,
        }
    }

    /// Snowball sheds a puff of snow on heavy hard impacts (retaining at least 55% mass).
    fn shed_snow(&mut self, impact_speed: f32) {
        if self.ammo != AmmoKind::Snowball || impact_speed < 4.5 {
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
}

impl BlockBody {
    fn from_spec(id: usize, spec: BlockSpec) -> Self {
        let props = spec.material.props();
        let area = (spec.w * spec.h).max(0.12);
        let mass = (area * props.density).clamp(0.45, 11.0);
        let inertia = mass * (spec.w * spec.w + spec.h * spec.h) / 12.0;
        // Scale HP gently with cross-section so stout piers survive more than thin slats
        let area_scale = area.sqrt().clamp(0.75, 1.38);
        let hp = props.base_hp * area_scale;
        Self {
            id,
            pos: Vec2::new(spec.x, spec.y),
            vel: Vec2::ZERO,
            angle: 0.0,
            ang_vel: 0.0,
            half: Vec2::new(spec.w * 0.5, spec.h * 0.5),
            material: spec.material,
            mass,
            inv_mass: 1.0 / mass,
            inv_inertia: 1.0 / inertia.max(0.02),
            hp,
            max_hp: hp,
            destroyed: false,
            awake: false,
            sleep_timer: 0.0,
            is_shard: false,
            fracture_grace: 0.0,
            fuse_timer: None,
        }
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
    pub awake: bool,
    pub grounded: bool,
    pub sleep_timer: f32,
    pub wobbled_notified: bool,
    pub ko_time: f32,
    pub idle_phase: f32,
}

impl ElfTarget {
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

#[derive(Clone, Debug)]
pub struct SiegeSim {
    pub fort: FortId,
    pub phase: SiegePhase,
    pub blocks: Vec<BlockBody>,
    pub elves: Vec<ElfTarget>,
    pub projectile: Option<Projectile>,
    pub shots_left: u8,
    pub bombs_left: u8,
    pub shots_fired: u8,
    pub score: u32,
    pub elapsed: f32,
    pub catapult_arm_anim: f32,
    pub fort_min_x: f32,
    pub fort_max_x: f32,
    pub fort_max_y: f32,
    pub last_shot: Option<LaunchCommand>,
    pub last_impact_pos: Option<Vec2>,
    pub elves_knocked_this_shot: u8,
    next_block_id: usize,
    settle_timer: f32,
    flight_timer: f32,
    pending_blasts: Vec<(Vec2, f32, f32)>,
    events: Vec<SiegeEvent>,
    rng: Rng,
}

impl SiegeSim {
    pub fn new(seed: u64) -> Self {
        let mut sim = Self {
            fort: FortId::GingerbreadGate,
            phase: SiegePhase::Aiming,
            blocks: Vec::new(),
            elves: Vec::new(),
            projectile: None,
            shots_left: 4,
            bombs_left: 1,
            shots_fired: 0,
            score: 0,
            elapsed: 0.0,
            catapult_arm_anim: 0.0,
            fort_min_x: 3.5,
            fort_max_x: 11.5,
            fort_max_y: 6.4,
            last_shot: None,
            last_impact_pos: None,
            elves_knocked_this_shot: 0,
            next_block_id: 0,
            settle_timer: 0.0,
            flight_timer: 0.0,
            pending_blasts: Vec::new(),
            events: Vec::new(),
            rng: Rng::new(seed),
        };
        sim.load_fort(FortId::GingerbreadGate);
        sim
    }

    pub fn load_fort(&mut self, fort: FortId) {
        self.fort = fort;
        self.phase = SiegePhase::Aiming;
        self.projectile = None;
        self.shots_left = fort.shot_limit();
        self.bombs_left = fort.bomb_limit();
        self.shots_fired = 0;
        self.score = 0;
        self.settle_timer = 0.0;
        self.flight_timer = 0.0;
        self.catapult_arm_anim = 0.0;
        self.last_shot = None;
        self.last_impact_pos = None;
        self.elves_knocked_this_shot = 0;
        self.pending_blasts.clear();
        self.events.clear();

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

        self.elves = bp
            .elves
            .into_iter()
            .enumerate()
            .map(|(i, spawn)| {
                let p = Vec2::new(spawn.x, spawn.y + ELF_COM_Y);
                let (hp, helmet) = match spawn.kind {
                    ElfKind::Scout => (26.0, false),
                    ElfKind::ArmoredCaptain => (48.0, true),
                };
                ElfTarget {
                    id: i,
                    name: spawn.name,
                    archetype: spawn.archetype,
                    kind: spawn.kind,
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
                    awake: false,
                    grounded: true,
                    sleep_timer: 0.0,
                    wobbled_notified: false,
                    ko_time: 0.0,
                    idle_phase: self.rng.range_f32(0.0, std::f32::consts::TAU),
                }
            })
            .collect();
    }

    pub fn fort_center_x(&self) -> f32 {
        0.5 * (self.fort_min_x + self.fort_max_x)
    }

    pub fn fort_distance(&self) -> f32 {
        (self.fort_center_x() - LAUNCH_ORIGIN.x).max(1.0)
    }

    /// Current horizontal arctic wind acceleration (m/s^2) including gentle gusts.
    pub fn current_wind_x(&self) -> f32 {
        let base = self.fort.base_wind_x();
        let amp = self.fort.wind_gust_amp();
        if amp.abs() < 1e-4 {
            base
        } else {
            base + (self.elapsed * 0.65).sin() * amp
        }
    }

    pub fn remaining_elves(&self) -> usize {
        self.elves.iter().filter(|e| !e.knocked).count()
    }

    pub fn drain_events(&mut self) -> Vec<SiegeEvent> {
        std::mem::take(&mut self.events)
    }

    /// Wake every block and elf (useful for testing structural stacking stability).
    pub fn wake_all(&mut self) {
        for b in &mut self.blocks {
            if !b.destroyed {
                b.awake = true;
                b.sleep_timer = 0.0;
            }
        }
        for e in &mut self.elves {
            e.awake = true;
            e.sleep_timer = 0.0;
        }
    }

    pub fn fire(&mut self, mut cmd: LaunchCommand) -> bool {
        if self.phase != SiegePhase::Aiming || self.shots_left == 0 {
            return false;
        }
        // Enforce finite Ornament Bomb supply!
        if cmd.ammo == AmmoKind::OrnamentBomb {
            if self.bombs_left == 0 {
                cmd.ammo = AmmoKind::Snowball;
            } else {
                self.bombs_left -= 1;
            }
        }
        self.shots_left -= 1;
        self.shots_fired += 1;
        self.last_shot = Some(cmd);
        self.last_impact_pos = None;
        self.elves_knocked_this_shot = 0;
        for e in &mut self.elves {
            e.wobbled_notified = false;
        }
        self.projectile = Some(Projectile::from_launch(cmd));
        self.phase = SiegePhase::InFlight;
        self.flight_timer = 0.0;
        self.settle_timer = 0.0;
        self.catapult_arm_anim = 1.0;
        self.events.push(SiegeEvent::CatapultFired { ammo: cmd.ammo });
        true
    }

    /// Mid-air detonation when the player taps while an Ornament Bomb is in flight!
    pub fn detonate_active_bomb(&mut self) -> bool {
        let Some(proj) = self.projectile.as_mut() else {
            return false;
        };
        if !proj.active || proj.ammo != AmmoKind::OrnamentBomb {
            return false;
        }
        let pos = proj.pos;
        proj.active = false;
        self.last_impact_pos = Some(pos);
        self.pending_blasts.push((pos, 3.65, 31.0));
        self.phase = SiegePhase::Settling;
        true
    }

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

        let sub_dt = dt / (SUBSTEPS as f32);
        let wind_x = self.current_wind_x();

        for _ in 0..SUBSTEPS {
            self.tick_keg_fuses(sub_dt);
            self.process_pending_blasts();
            self.integrate_velocities(sub_dt, wind_x);
            self.step_projectile_swept(sub_dt);
            self.solve_block_contacts(sub_dt);
            self.resolve_elf_collisions(sub_dt);
            self.integrate_positions(sub_dt);
            self.update_sleep_states(sub_dt);
            self.cleanup_destroyed_blocks();
        }

        if matches!(self.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            self.flight_timer += dt;
            let right_oob = self.fort_max_x + 14.0;

            if let Some(proj) = &self.projectile {
                let done_proj = !proj.active
                    || proj.pos.x > right_oob
                    || proj.pos.x < -16.5
                    || proj.pos.y < -3.0
                    || (proj.impacted && proj.vel.length() < 0.38)
                    || proj.age > 7.5;
                if done_proj && self.phase == SiegePhase::InFlight {
                    self.phase = SiegePhase::Settling;
                }
            } else if self.phase == SiegePhase::InFlight {
                self.phase = SiegePhase::Settling;
            }

            if self.phase == SiegePhase::Settling {
                let any_fusing = self
                    .blocks
                    .iter()
                    .any(|b| !b.destroyed && b.fuse_timer.is_some());
                let max_block_v = self
                    .blocks
                    .iter()
                    .filter(|b| !b.destroyed && b.awake)
                    .map(|b| b.vel.length() + b.ang_vel.abs() * 0.35)
                    .fold(0.0_f32, f32::max);
                let max_elf_v = self
                    .elves
                    .iter()
                    .filter(|e| e.awake)
                    .map(|e| e.vel.length() + e.ang_vel.abs() * 0.22)
                    .fold(0.0_f32, f32::max);
                let calm = (!any_fusing
                    && self.pending_blasts.is_empty()
                    && max_block_v < 0.30
                    && max_elf_v < 0.32)
                    || self.flight_timer > 9.0;
                if calm {
                    self.settle_timer += dt;
                    if self.settle_timer >= 0.56 || self.flight_timer > 9.6 {
                        self.projectile = None;
                        if self.remaining_elves() == 0 {
                            let bonus =
                                (self.shots_left as u32) * 450 + (self.bombs_left as u32) * 250;
                            self.score += bonus;
                            self.phase = SiegePhase::Victory;
                            self.events.push(SiegeEvent::Victory { bonus });
                        } else if self.shots_left == 0 {
                            self.phase = SiegePhase::OutOfAmmo;
                            self.events.push(SiegeEvent::OutOfAmmo);
                        } else {
                            self.phase = SiegePhase::Aiming;
                        }
                    }
                } else {
                    self.settle_timer = 0.0;
                }
            }
        }
    }

    fn tick_keg_fuses(&mut self, dt: f32) {
        let mut detonated: Vec<(usize, Vec2, Vec2)> = Vec::new();
        for (idx, b) in self.blocks.iter_mut().enumerate() {
            if b.destroyed {
                continue;
            }
            if let Some(ref mut fuse) = b.fuse_timer {
                *fuse -= dt;
                if *fuse <= 0.0 {
                    b.destroyed = true;
                    detonated.push((idx, b.pos, b.half));
                }
            }
        }
        for (_, pos, half) in detonated {
            self.score += BlockMaterial::OrnamentKeg.props().break_score;
            self.events.push(SiegeEvent::BlockBroken {
                pos,
                material: BlockMaterial::OrnamentKeg,
                fractured: false,
            });
            self.wake_above(pos.x, pos.y, half.x);
            self.wake_region(pos, 2.8);
            self.pending_blasts.push((pos, 3.95, 35.0));
        }
    }

    fn wake_region(&mut self, center: Vec2, radius: f32) {
        let r2 = radius * radius;
        for b in &mut self.blocks {
            if !b.destroyed && b.pos.distance_squared(center) <= r2 {
                b.awake = true;
                b.sleep_timer = 0.0;
            }
        }
        for e in &mut self.elves {
            if e.pos.distance_squared(center) <= r2 {
                e.awake = true;
                e.sleep_timer = 0.0;
            }
        }
    }

    fn wake_above(&mut self, x: f32, y: f32, half_x: f32) {
        for b in &mut self.blocks {
            if !b.destroyed
                && b.pos.y >= y - 0.12
                && (b.pos.x - x).abs() <= half_x + b.half.x + 0.35
            {
                b.awake = true;
                b.sleep_timer = 0.0;
            }
        }
        for e in &mut self.elves {
            if e.pos.y >= y - 0.12 && (e.pos.x - x).abs() <= half_x + e.radius + 0.45 {
                e.awake = true;
                e.sleep_timer = 0.0;
            }
        }
    }

    fn process_pending_blasts(&mut self) {
        if self.pending_blasts.is_empty() {
            return;
        }
        let blasts = std::mem::take(&mut self.pending_blasts);
        for (origin, radius, force) in blasts {
            self.last_impact_pos = Some(origin);
            self.events.push(SiegeEvent::Explosion { pos: origin, radius });
            self.wake_region(origin, radius * 1.45);

            for b in &mut self.blocks {
                if b.destroyed {
                    continue;
                }
                let diff = b.pos - origin;
                let dist = diff.length();
                if dist > radius {
                    continue;
                }
                b.awake = true;
                b.sleep_timer = 0.0;
                let props = b.material.props();
                let falloff = (1.0 - dist / radius).powf(0.88);
                let dir = if dist > 1e-3 {
                    (diff / dist + Vec2::new(0.0, 0.32)).normalize()
                } else {
                    Vec2::Y
                };
                b.vel += dir * (force * falloff * b.inv_mass * 0.72);
                b.ang_vel += (diff.x.signum() * -5.2) * falloff * (1.0 / b.mass.sqrt().max(0.6));
                let blast_dmg = 54.0 * falloff * props.blast_dmg_mult;
                b.hp -= blast_dmg;
            }

            let mut elf_hits: Vec<(usize, f32, Vec2, Vec2)> = Vec::new();
            for e in &self.elves {
                let (foot, head) = e.capsule_endpoints();
                let cp = closest_point_on_segment(origin, foot, head);
                let diff = cp - origin;
                let dist = diff.length();
                if dist > radius * 1.12 {
                    continue;
                }
                let falloff = (1.0 - dist / (radius * 1.12)).clamp(0.06, 1.0);
                let dir = if dist > 1e-3 {
                    (diff / dist + Vec2::new(0.0, 0.56)).normalize()
                } else {
                    Vec2::Y
                };
                // Apply blast slightly off-center toward the closer end for dramatic cartwheels!
                let hit_pt = cp + Vec2::new(0.0, 0.14);
                elf_hits.push((e.id, falloff, dir, hit_pt));
            }
            for (elf_id, falloff, dir, hit_pt) in elf_hits {
                let impulse = dir * (force * falloff * 0.52);
                let dmg = 66.0 * falloff;
                if let Some(e) = self.elves.get_mut(elf_id) {
                    e.awake = true;
                    e.sleep_timer = 0.0;
                    e.apply_impulse(impulse, hit_pt);
                }
                let extra_spin = if dir.x >= 0.0 { -5.5 } else { 5.5 } * falloff;
                self.damage_elf(elf_id, dmg, Vec2::ZERO, extra_spin, true);
            }
        }
    }

    fn damage_elf(
        &mut self,
        elf_id: usize,
        raw_dmg: f32,
        vel_kick: Vec2,
        ang_kick: f32,
        is_blast: bool,
    ) {
        let Some(e) = self.elves.get_mut(elf_id) else {
            return;
        };
        e.awake = true;
        e.sleep_timer = 0.0;
        e.vel += vel_kick;
        e.ang_vel = (e.ang_vel + ang_kick).clamp(-16.0, 16.0);

        if e.knocked || raw_dmg <= 0.0 {
            return;
        }

        // Armored Captain helmet absorbs the first moderate hit and pops off with a CLANG!
        if e.helmet_intact && raw_dmg >= 10.0 {
            e.helmet_intact = false;
            let pos = e.head_world_pos();
            self.events.push(SiegeEvent::HelmetPopped { elf_id, pos });
            // Extreme blasts or direct high-speed smashes carry overflow damage through the helmet
            let overflow = if is_blast {
                (raw_dmg - 26.0).max(0.0)
            } else {
                (raw_dmg - 22.0).max(0.0)
            };
            e.hp -= overflow;
        } else {
            e.hp -= raw_dmg;
        }

        if e.hp <= 0.0 {
            e.knocked = true;
            e.ko_time = 0.0;
            self.elves_knocked_this_shot = self.elves_knocked_this_shot.saturating_add(1);
            let pos = e.pos;
            let pts = match e.kind {
                ElfKind::Scout => 500,
                ElfKind::ArmoredCaptain => 750,
            };
            self.score += pts;
            self.events.push(SiegeEvent::ElfKnocked { elf_id, pos });
        }
    }

    fn integrate_velocities(&mut self, dt: f32, wind_x: f32) {
        if let Some(proj) = &mut self.projectile {
            if proj.active {
                proj.age += dt;
                proj.vel.y -= GRAVITY * dt;
                // Arctic wind accelerates projectiles in flight (stronger effect when airborne!)
                let wind_factor = if proj.pos.y > proj.radius + 0.15 {
                    1.0
                } else {
                    0.25
                };
                proj.vel.x += wind_x * wind_factor * dt;
                // Light aerodynamic drag tuned for crisp long-range arcs
                let drag = (1.0 - 0.026 * dt).max(0.0);
                proj.vel *= drag;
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
    fn step_projectile_swept(&mut self, dt: f32) {
        let Some(proj) = &self.projectile else {
            return;
        };
        if !proj.active {
            return;
        }
        let travel = proj.vel.length() * dt;
        let max_step = (proj.radius * 0.28).max(0.06);
        let micro_steps = ((travel / max_step).ceil() as usize).clamp(1, 6);
        let micro_dt = dt / (micro_steps as f32);

        for _ in 0..micro_steps {
            if let Some(p) = &mut self.projectile {
                if !p.active {
                    break;
                }
                p.pos += p.vel * micro_dt;
                p.angle += p.ang_vel * micro_dt;
            } else {
                break;
            }
            self.resolve_projectile_collisions();
        }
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

                let a_awake = self.blocks[i].awake;
                let b_awake = self.blocks[j].awake;

                // Wake sleeping neighbors on genuine contact velocity or meaningful overlap
                if !a_awake || !b_awake {
                    let mut should_wake = false;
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
                        self.blocks[i].awake = true;
                        self.blocks[i].sleep_timer = 0.0;
                        self.blocks[j].awake = true;
                        self.blocks[j].sleep_timer = 0.0;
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

        for iter in 0..VELOCITY_ITERATIONS {
            for c in &mut ground_contacts {
                let b = &mut self.blocks[c.body];
                let r = c.point - b.pos;
                let rn = cross2(r, Vec2::Y);
                let k_n = b.inv_mass + rn * rn * b.inv_inertia;
                let v_pt = b.velocity_at(c.point);
                let vn = v_pt.y;
                let bounce_bias = if iter == 0 && c.init_vn < -1.8 {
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
                let bounce_bias = if iter == 0 && c.init_vn < -1.9 {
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
            for c in &pair_contacts {
                if let Some(m) = sat_obb_obb_manifold(&self.blocks[c.a], &self.blocks[c.b]) {
                    let max_p = m.pens[..m.count]
                        .iter()
                        .copied()
                        .fold(0.0_f32, f32::max);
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
                let b = &mut self.blocks[c.body];
                if b.fracture_grace > 0.0 {
                    continue;
                }
                let props = b.material.props();
                let dmg = (impact - 3.3) * 6.0 * props.impact_dmg_mult;
                b.hp -= dmg;
                if impact > 4.8 {
                    self.events.push(SiegeEvent::BlockImpact {
                        pos: c.point,
                        intensity: (impact / 11.0).clamp(0.2, 0.9),
                        material: b.material,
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
                if self.blocks[c.a].fracture_grace <= 0.0 {
                    self.blocks[c.a].hp -= base_dmg * ratio_to_a * pa.impact_dmg_mult;
                }
                if self.blocks[c.b].fracture_grace <= 0.0 {
                    self.blocks[c.b].hp -= base_dmg * ratio_to_b * pb.impact_dmg_mult;
                }

                if impact > 3.4 {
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
                if crush_a > 0.0 && self.blocks[c.a].fracture_grace <= 0.0 {
                    self.blocks[c.a].hp -= crush_a * dt * 0.45 * pa.impact_dmg_mult;
                }
                let crush_b = force_equiv - pb.crush_threshold * 14.0;
                if crush_b > 0.0 && self.blocks[c.b].fracture_grace <= 0.0 {
                    self.blocks[c.b].hp -= crush_b * dt * 0.45 * pb.impact_dmg_mult;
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
                    b.vel = Vec2::ZERO;
                    b.ang_vel = 0.0;
                    b.awake = false;
                }
            } else {
                b.sleep_timer = 0.0;
            }
        }
        for e in &mut self.elves {
            if !e.awake {
                continue;
            }
            // Only sleep when grounded and nearly motionless (fallen flat or standing upright)
            let stable_angle = !e.knocked && e.angle.abs() < 0.14
                || e.knocked && (e.angle.abs() - std::f32::consts::FRAC_PI_2).abs() < 0.35;
            if e.grounded
                && e.vel.length_squared() < 0.016
                && e.ang_vel.abs() < 0.09
                && (stable_angle || e.sleep_timer > 0.35)
            {
                e.sleep_timer += dt;
                if e.sleep_timer > 0.58 {
                    e.vel = Vec2::ZERO;
                    e.ang_vel = 0.0;
                    e.awake = false;
                }
            } else {
                e.sleep_timer = 0.0;
            }
        }
    }

    fn resolve_projectile_collisions(&mut self) {
        let Some(mut proj) = self.projectile.take() else {
            return;
        };
        if !proj.active {
            self.projectile = Some(proj);
            return;
        }

        // 1. Projectile vs Snow Ground (`y = 0.0`)
        if proj.pos.y < proj.radius {
            let impact_vy = -proj.vel.y;
            proj.pos.y = proj.radius;
            if !proj.impacted {
                self.last_impact_pos = Some(proj.pos);
            }
            proj.impacted = true;
            if proj.ammo == AmmoKind::OrnamentBomb && impact_vy > 1.8 {
                proj.active = false;
                self.pending_blasts.push((proj.pos, 3.65, 31.0));
                self.projectile = Some(proj);
                return;
            }
            if impact_vy > 1.4 {
                proj.vel.y = impact_vy * 0.28;
                proj.vel.x *= 0.78;
                proj.ang_vel = -proj.vel.x / proj.radius;
            } else {
                proj.vel.y = 0.0;
                proj.vel.x *= 0.965;
                proj.ang_vel = -proj.vel.x / proj.radius;
            }
        }

        // 2. Projectile vs Fort Blocks (with material restitution, spin friction & brittle punch-through!)
        let mut wake_centers: Vec<Vec2> = Vec::new();
        for b in &mut self.blocks {
            if b.destroyed {
                continue;
            }
            let Some((normal, pen, contact)) = circle_vs_obb(proj.pos, proj.radius, b) else {
                continue;
            };
            if !proj.impacted {
                self.last_impact_pos = Some(contact);
            }
            proj.impacted = true;
            b.awake = true;
            b.sleep_timer = 0.0;
            wake_centers.push(b.pos);

            if proj.ammo == AmmoKind::OrnamentBomb {
                proj.active = false;
                self.pending_blasts.push((contact, 3.65, 31.0));
                break;
            }

            let props = b.material.props();
            let rel_v = b.velocity_at(contact) - proj.vel;
            let vn = rel_v.dot(normal);

            if vn < 0.0 {
                let hit_speed = -vn;
                let momentum_scale = (proj.mass / SNOWBALL_MASS).clamp(0.55, 1.15);
                let dmg = hit_speed * 5.0 * momentum_scale * props.snowball_dmg_mult;
                let will_shatter = b.hp - dmg <= 0.0 && b.material != BlockMaterial::OrnamentKeg;
                b.hp -= dmg;

                // Positional separation (reduced if snowball punches right through shattering brittle ice!)
                let inv_sum = proj.inv_mass + b.inv_mass;
                let sep_factor = if will_shatter && b.material == BlockMaterial::Ice {
                    0.35
                } else {
                    1.0
                };
                proj.pos -= normal * (pen * proj.inv_mass / inv_sum * sep_factor);
                b.pos += normal * (pen * b.inv_mass / inv_sum);

                let rb = contact - b.pos;
                let rnb = cross2(rb, normal);
                let denom = inv_sum + rnb * rnb * b.inv_inertia;
                // Material-driven bounce: Marshmallow bounces snowballs hard!
                let restitution = if will_shatter && b.material == BlockMaterial::Ice {
                    0.02
                } else {
                    props.restitution.max(0.18)
                };
                let jn = -(1.0 + restitution) * vn / denom.max(1e-5);
                let j_vec = normal * jn;

                // Punch-through momentum retention when shattering brittle ice/thin gingerbread
                let proj_recoil = if will_shatter { 0.42 } else { 1.0 };
                proj.vel -= j_vec * (proj.inv_mass * proj_recoil);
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

                // Snowball sheds snow on hard non-marshmallow hits
                if b.material != BlockMaterial::Marshmallow {
                    proj.shed_snow(hit_speed);
                }

                if hit_speed > 1.6 {
                    self.events.push(SiegeEvent::BlockImpact {
                        pos: contact,
                        intensity: (hit_speed / 12.0).clamp(0.24, 1.0),
                        material: b.material,
                    });
                }
            }
        }

        // 3. Projectile vs Garrison Elves (true capsule contact with head/foot torque!)
        if proj.active {
            let mut hit_elves: Vec<(usize, Vec2, f32, Vec2)> = Vec::new();
            for e in &self.elves {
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
                let contact = cp - normal * e.radius;
                hit_elves.push((e.id, normal, min_d - dist, contact));
            }

            for (elf_id, normal, pen, contact) in hit_elves {
                if !proj.impacted {
                    self.last_impact_pos = Some(contact);
                }
                proj.impacted = true;
                wake_centers.push(contact);

                if proj.ammo == AmmoKind::OrnamentBomb {
                    proj.active = false;
                    self.pending_blasts.push((contact, 3.65, 31.0));
                    break;
                }

                let rel_v = self.elves[elf_id].velocity_at(contact) - proj.vel;
                let vn = rel_v.dot(normal);
                let impact_speed = (-vn).max(proj.vel.length() * 0.72);
                let re = contact - self.elves[elf_id].pos;
                let rne = cross2(re, normal);
                let denom = proj.inv_mass + ELF_INV_MASS + rne * rne * ELF_INV_INERTIA;
                let jn = (1.28 * impact_speed / denom.max(1e-5)).max(4.5);
                let impulse = normal * jn + Vec2::new(0.0, 2.4);

                if let Some(e) = self.elves.get_mut(elf_id) {
                    e.awake = true;
                    e.sleep_timer = 0.0;
                    e.pos += normal * pen;
                    e.apply_impulse(impulse, contact);
                }
                proj.vel -= normal * (jn * proj.inv_mass * 0.45);
                proj.vel *= 0.88;

                // Headshots deal crisp bonus bonk damage!
                let head_bias = (contact.y - self.elves[elf_id].pos.y).max(0.0);
                let dmg = (impact_speed * (4.4 + head_bias * 2.5)).max(18.0);
                self.damage_elf(elf_id, dmg, Vec2::ZERO, 0.0, false);
            }
        }

        self.projectile = Some(proj);
        for c in wake_centers {
            self.wake_region(c, 3.2);
        }
    }

    fn resolve_elf_collisions(&mut self, dt: f32) {
        let elf_count = self.elves.len();
        let mut dmg_queue: Vec<(usize, f32, Vec2, f32)> = Vec::new();
        let mut wobble_events: Vec<(usize, Vec2)> = Vec::new();

        for i in 0..elf_count {
            if !self.elves[i].awake {
                continue;
            }
            self.elves[i].grounded = false;
            let mut up_support_j = 0.0_f32;
            let mut down_crush_j = 0.0_f32;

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

                    // Fall slam damage (landing on your head hurts even more!)
                    let head_mult = if end_idx == 1 { 1.35 } else { 1.0 };
                    if impact > 4.1 {
                        let fall_dmg = (impact - 3.4) * 14.0 * head_mult;
                        dmg_queue.push((i, fall_dmg, Vec2::ZERO, 0.0));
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

                for (s_idx, &sample_center) in samples.iter().enumerate() {
                    let Some((normal, pen, contact)) =
                        circle_vs_obb(sample_center, erad, &self.blocks[b_idx])
                    else {
                        continue;
                    };
                    // `normal` points from elf sphere -> block
                    self.elves[i].pos -= normal * (pen * 0.78);

                    if -normal.y > 0.55 {
                        self.elves[i].grounded = true;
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
                        let blk_inv_m = if self.blocks[b_idx].awake {
                            self.blocks[b_idx].inv_mass
                        } else {
                            0.0
                        };
                        let blk_inv_i = if self.blocks[b_idx].awake {
                            self.blocks[b_idx].inv_inertia
                        } else {
                            0.0
                        };
                        let denom = ELF_INV_MASS
                            + rne * rne * ELF_INV_INERTIA
                            + blk_inv_m
                            + rnb * rnb * blk_inv_i;
                        let rest = if impact > 1.9 {
                            (props.restitution * 0.55).max(0.14)
                        } else {
                            0.0
                        };
                        let jn = -(1.0 + rest) * vn / denom.max(1e-5);
                        let j_vec = normal * jn;

                        self.elves[i].apply_impulse(-j_vec, contact);
                        if self.blocks[b_idx].awake {
                            self.blocks[b_idx].apply_impulse(j_vec * 0.45, contact);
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
                        if self.blocks[b_idx].awake {
                            self.blocks[b_idx].apply_impulse(jt_vec * 0.35, contact);
                        }

                        // Block slam / crushing damage scaled by block mass and material
                        let mat_crush_mult = if self.blocks[b_idx].material == BlockMaterial::Marshmallow {
                            0.32
                        } else {
                            1.0
                        };
                        let head_mult = if s_idx == 2 { 1.25 } else { 1.0 };
                        if impact > 2.45 {
                            let mass_factor = self.blocks[b_idx].mass.sqrt().clamp(0.75, 2.35);
                            let dmg =
                                (impact - 2.15) * 9.8 * mass_factor * mat_crush_mult * head_mult;
                            dmg_queue.push((i, dmg, Vec2::ZERO, 0.0));
                        }
                    }
                }
            }

            // 3. Pinch/Crush detection: heavy slab pressing down while elf is trapped on a floor!
            let pinch = up_support_j.min(down_crush_j);
            if pinch > 0.65 && !self.elves[i].knocked {
                let crush_dmg = (pinch / dt.max(1e-4)) * 0.085;
                if crush_dmg > 3.0 {
                    dmg_queue.push((i, crush_dmg.min(34.0), Vec2::ZERO, 0.0));
                }
            }

            // 4. Comic wobble notification + high-fall / flung / topple KO checks
            if !self.elves[i].knocked
                && !self.elves[i].wobbled_notified
                && self.elves[i].angle.abs() > 0.38
            {
                self.elves[i].wobbled_notified = true;
                wobble_events.push((i, self.elves[i].pos));
            }

            let fallen_far = self.elves[i].home_pos.y - self.elves[i].pos.y > 2.35
                && self.elves[i].pos.y <= ELF_COM_Y + 0.25;
            let hurled_away = self.elves[i].pos.distance(self.elves[i].home_pos) > 3.5
                || self.elves[i].vel.length() > 6.2;
            let tipped_over = self.elves[i].angle.abs() > 1.28
                && (self.elves[i].vel.length() > 1.6
                    || (self.elves[i].home_pos.y - self.elves[i].pos.y) > 0.85
                    || self.elves[i].pos.distance(self.elves[i].home_pos) > 1.2);
            if !self.elves[i].knocked && (fallen_far || hurled_away || tipped_over) {
                let topple_dmg = if fallen_far || hurled_away { 28.0 } else { 14.0 };
                dmg_queue.push((i, topple_dmg, Vec2::ZERO, 0.0));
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

                self.elves[i].awake = true;
                self.elves[i].sleep_timer = 0.0;
                self.elves[j].awake = true;
                self.elves[j].sleep_timer = 0.0;
                self.elves[i].pos -= normal * pen;
                self.elves[j].pos += normal * pen;

                let rel_v = self.elves[j].velocity_at(contact) - self.elves[i].velocity_at(contact);
                let vn = rel_v.dot(normal);
                if vn < 0.0 {
                    let ra = contact - self.elves[i].pos;
                    let rb = contact - self.elves[j].pos;
                    let rna = cross2(ra, normal);
                    let rnb = cross2(rb, normal);
                    let denom =
                        2.0 * ELF_INV_MASS + (rna * rna + rnb * rnb) * ELF_INV_INERTIA;
                    let jn = -(1.0 + 0.38) * vn / denom.max(1e-5);
                    let j_vec = normal * jn;
                    self.elves[i].apply_impulse(-j_vec, contact);
                    self.elves[j].apply_impulse(j_vec, contact);

                    if -vn > 3.0 {
                        let dmg = (-vn - 2.6) * 9.5;
                        dmg_queue.push((i, dmg * 0.65, Vec2::ZERO, 0.0));
                        dmg_queue.push((j, dmg, Vec2::ZERO, 0.0));
                    }
                }
            }
        }

        for (elf_id, pos) in wobble_events {
            self.events.push(SiegeEvent::ElfWobbled { elf_id, pos });
        }
        for (elf_id, dmg, kick, spin) in dmg_queue {
            self.damage_elf(elf_id, dmg, kick, spin, false);
        }
    }

    fn cleanup_destroyed_blocks(&mut self) {
        let mut newly_broken: Vec<(usize, Vec2, Vec2, Vec2, f32, f32, BlockMaterial, bool)> =
            Vec::new();

        for (idx, b) in self.blocks.iter_mut().enumerate() {
            if b.destroyed || b.hp > 0.0 {
                continue;
            }
            // Ornament Kegs arm a brief sizzling fuse for cascading chain reactions!
            if b.material == BlockMaterial::OrnamentKeg {
                if b.fuse_timer.is_none() {
                    b.fuse_timer = Some(0.11);
                    b.awake = true;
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
            self.score += pts;
            newly_broken.push((
                idx,
                b.pos,
                b.half,
                b.vel,
                b.angle,
                b.ang_vel,
                b.material,
                b.is_shard,
            ));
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
                    });
                    spawned_shards += 1;
                }
            }

            self.wake_above(pos.x, pos.y, half.x);
            self.wake_region(pos, 2.6);
        }
    }

    /// Diegetic 3D launch trajectory arc that communicates BOTH angle & power without any floating UI!
    /// - During Angle stage (`power_stage = false`): concise fixed-time directional arc showing launch elevation.
    /// - During Power stage (`power_stage = true`): arc physically stretches & curves outward with power,
    ///   still stopping short of spoiling exact fort impact (especially in wind!).
    pub fn predict_trajectory_guide(
        cmd: LaunchCommand,
        power_stage: bool,
        max_points: usize,
    ) -> Vec<Vec3> {
        let mut proj = Projectile::from_launch(cmd);
        let dt = 1.0 / 60.0;
        let max_preview_time = if power_stage {
            0.26 + cmd.power.clamp(0.0, 1.0) * 0.68
        } else {
            0.44
        };
        let max_x = LAUNCH_ORIGIN.x + if power_stage { 16.5 } else { 8.5 };

        let mut t = 0.0_f32;
        let mut pts = Vec::with_capacity(max_points.max(2));
        pts.push(Vec3::new(proj.pos.x, proj.pos.y, 0.0));
        let mut step = 0usize;

        while pts.len() < max_points && t < max_preview_time {
            proj.vel.y -= GRAVITY * dt;
            proj.vel *= (1.0 - 0.026 * dt).max(0.0);
            proj.pos += proj.vel * dt;
            t += dt;
            step += 1;
            if proj.pos.y <= 0.14 || proj.pos.x > max_x {
                pts.push(Vec3::new(proj.pos.x, proj.pos.y.max(0.14), 0.0));
                break;
            }
            if step % 3 == 0 {
                pts.push(Vec3::new(proj.pos.x, proj.pos.y, 0.0));
            }
        }
        pts
    }

    /// Predict a short partial launch arc in calm air (wrapper around `predict_trajectory_guide`).
    pub fn predict_trajectory_partial(cmd: LaunchCommand, max_points: usize) -> Vec<Vec3> {
        Self::predict_trajectory_guide(cmd, true, max_points)
    }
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
mod tests {
    use super::*;

    #[test]
    fn all_six_forts_have_zero_initial_overlap_and_stay_stable_even_when_awake() {
        for fort in FortId::ALL {
            let mut sim = SiegeSim::new(42);
            sim.load_fort(fort);

            // Check no two blocks overlap deeply at spawn
            for i in 0..sim.blocks.len() {
                for j in (i + 1)..sim.blocks.len() {
                    if let Some(m) = sat_obb_obb_manifold(&sim.blocks[i], &sim.blocks[j]) {
                        let max_pen = m.pens[..m.count].iter().copied().fold(0.0_f32, f32::max);
                        assert!(
                            max_pen < 0.015,
                            "fort {fort:?} blocks {} and {} overlap by {max_pen:.4} at spawn",
                            i,
                            j
                        );
                    }
                }
            }

            // Now WAKE EVERY BLOCK AND ELF and simulate 2 full seconds under gravity!
            // With true 2-point contact manifolds & accumulated impulses, every fort must stay standing!
            let initial_positions: Vec<Vec2> = sim.blocks.iter().map(|b| b.pos).collect();
            sim.wake_all();
            for _ in 0..240 {
                sim.step(1.0 / 120.0);
            }
            for (b, init) in sim.blocks.iter().zip(initial_positions.iter()) {
                assert!(!b.destroyed, "fort {fort:?} block {} broke while standing!", b.id);
                let drift = b.pos.distance(*init);
                assert!(
                    drift < 0.14,
                    "fort {fort:?} block {} ({:?}) drifted {drift:.3}m when awake under gravity!",
                    b.id,
                    b.material
                );
                assert!(
                    b.angle.abs() < 0.10,
                    "fort {fort:?} block {} tipped {:.3} rad while standing!",
                    b.id,
                    b.angle
                );
            }
            for e in &sim.elves {
                assert!(
                    !e.knocked,
                    "fort {fort:?} elf {} ({}) knocked while standing: pos={:?} home={:?} vel={:?} angle={:.3} hp={:.1}",
                    e.id, e.name, e.pos, e.home_pos, e.vel, e.angle, e.hp
                );
            }
        }
    }

    #[test]
    fn ice_slides_much_further_than_gingerbread_due_to_low_friction() {
        let mut ice_sim = SiegeSim::new(1);
        ice_sim.blocks = vec![BlockBody::from_spec(
            0,
            BlockSpec {
                x: 0.0,
                y: 0.4,
                w: 0.8,
                h: 0.8,
                material: BlockMaterial::Ice,
            },
        )];
        ice_sim.elves.clear();
        ice_sim.blocks[0].awake = true;
        ice_sim.blocks[0].vel = Vec2::new(6.0, 0.0);

        let mut ginger_sim = SiegeSim::new(1);
        ginger_sim.blocks = vec![BlockBody::from_spec(
            0,
            BlockSpec {
                x: 0.0,
                y: 0.4,
                w: 0.8,
                h: 0.8,
                material: BlockMaterial::Gingerbread,
            },
        )];
        ginger_sim.elves.clear();
        ginger_sim.blocks[0].awake = true;
        ginger_sim.blocks[0].vel = Vec2::new(6.0, 0.0);

        for _ in 0..360 {
            ice_sim.step(1.0 / 120.0);
            ginger_sim.step(1.0 / 120.0);
        }

        assert!(
            ice_sim.blocks[0].pos.x > ginger_sim.blocks[0].pos.x * 2.0,
            "expected Ice ({:.2}m) to slide >2x further than Gingerbread ({:.2}m)",
            ice_sim.blocks[0].pos.x,
            ginger_sim.blocks[0].pos.x
        );
    }

    #[test]
    fn marshmallow_bounces_snowball_and_resists_blunt_damage_while_ice_shatters_into_shards() {
        // 1. Snowball into Marshmallow wall: bounces back & survives with high HP
        let mut marsh_sim = SiegeSim::new(2);
        marsh_sim.blocks = vec![BlockBody::from_spec(
            0,
            BlockSpec {
                x: 0.0,
                y: 1.0,
                w: 0.8,
                h: 2.0,
                material: BlockMaterial::Marshmallow,
            },
        )];
        marsh_sim.elves.clear();
        marsh_sim.projectile = Some(Projectile {
            pos: Vec2::new(-1.2, 1.0),
            vel: Vec2::new(12.0, 0.0),
            ..Projectile::from_launch(LaunchCommand {
                angle_rad: 0.0,
                power: 0.5,
                ammo: AmmoKind::Snowball,
            })
        });
        marsh_sim.phase = SiegePhase::InFlight;

        for _ in 0..30 {
            marsh_sim.step(1.0 / 120.0);
        }
        assert!(
            !marsh_sim.blocks[0].destroyed && marsh_sim.blocks[0].hp > marsh_sim.blocks[0].max_hp * 0.7,
            "marshmallow should absorb snowball damage, hp={}/{}",
            marsh_sim.blocks[0].hp,
            marsh_sim.blocks[0].max_hp
        );

        // 2. Snowball into Ice pillar: shatters & fractures into 2 physical shards!
        let mut ice_sim = SiegeSim::new(3);
        ice_sim.blocks = vec![BlockBody::from_spec(
            0,
            BlockSpec {
                x: 0.0,
                y: 1.0,
                w: 0.5,
                h: 2.0,
                material: BlockMaterial::Ice,
            },
        )];
        ice_sim.next_block_id = 1;
        ice_sim.elves.clear();
        ice_sim.projectile = Some(Projectile {
            pos: Vec2::new(-1.2, 1.0),
            vel: Vec2::new(14.0, 0.0),
            ..Projectile::from_launch(LaunchCommand {
                angle_rad: 0.0,
                power: 0.8,
                ammo: AmmoKind::Snowball,
            })
        });
        ice_sim.phase = SiegePhase::InFlight;

        for _ in 0..30 {
            ice_sim.step(1.0 / 120.0);
        }
        assert!(ice_sim.blocks[0].destroyed, "ice pillar should shatter on fast snowball hit");
        let spawned_shards = ice_sim.blocks.iter().filter(|b| b.is_shard).count();
        let alive_shards = ice_sim
            .blocks
            .iter()
            .filter(|b| b.is_shard && !b.destroyed)
            .count();
        assert_eq!(
            spawned_shards, 2,
            "shattering tall ice pillar should fracture into 2 physical shards"
        );
        assert!(
            alive_shards >= 1,
            "at least one fractured ice shard should still be tumbling after 0.25s"
        );
    }

    #[test]
    fn fruitcake_stone_resists_snowball_far_better_than_bomb() {
        let mut sim_sb = SiegeSim::new(4);
        sim_sb.blocks = vec![BlockBody::from_spec(
            0,
            BlockSpec {
                x: 0.0,
                y: 1.0,
                w: 0.7,
                h: 2.0,
                material: BlockMaterial::FruitcakeStone,
            },
        )];
        sim_sb.elves.clear();
        sim_sb.projectile = Some(Projectile {
            pos: Vec2::new(-1.2, 1.0),
            vel: Vec2::new(13.0, 0.0),
            ..Projectile::from_launch(LaunchCommand {
                angle_rad: 0.0,
                power: 0.7,
                ammo: AmmoKind::Snowball,
            })
        });
        sim_sb.phase = SiegePhase::InFlight;
        for _ in 0..30 {
            sim_sb.step(1.0 / 120.0);
        }
        let sb_dmg = sim_sb.blocks[0].max_hp - sim_sb.blocks[0].hp;

        let mut sim_bomb = SiegeSim::new(4);
        sim_bomb.blocks = vec![BlockBody::from_spec(
            0,
            BlockSpec {
                x: 0.0,
                y: 1.0,
                w: 0.7,
                h: 2.0,
                material: BlockMaterial::FruitcakeStone,
            },
        )];
        sim_bomb.elves.clear();
        sim_bomb.projectile = Some(Projectile {
            pos: Vec2::new(-1.2, 1.0),
            vel: Vec2::new(13.0, 0.0),
            ..Projectile::from_launch(LaunchCommand {
                angle_rad: 0.0,
                power: 0.7,
                ammo: AmmoKind::OrnamentBomb,
            })
        });
        sim_bomb.phase = SiegePhase::InFlight;
        for _ in 0..30 {
            sim_bomb.step(1.0 / 120.0);
        }
        let bomb_dmg = sim_bomb.blocks[0].max_hp - sim_bomb.blocks[0].hp;

        assert!(
            bomb_dmg > sb_dmg * 2.5,
            "expected bomb ({bomb_dmg:.1} dmg) to vastly outperform snowball ({sb_dmg:.1} dmg) vs FruitcakeStone"
        );
    }

    #[test]
    fn limited_bombs_and_wind_affect_shots() {
        let mut sim = SiegeSim::new(10);
        sim.load_fort(FortId::FrostingTower);
        assert_eq!(sim.bombs_left, 1);

        // First bomb consumes supply
        assert!(sim.fire(LaunchCommand {
            angle_rad: 38.0_f32.to_radians(),
            power: 0.70,
            ammo: AmmoKind::OrnamentBomb,
        }));
        assert_eq!(sim.bombs_left, 0);
        assert_eq!(sim.projectile.as_ref().unwrap().ammo, AmmoKind::OrnamentBomb);

        // Reset to aiming manually to test fallback when bombs_left == 0
        sim.phase = SiegePhase::Aiming;
        sim.projectile = None;
        assert!(sim.fire(LaunchCommand {
            angle_rad: 38.0_f32.to_radians(),
            power: 0.70,
            ammo: AmmoKind::OrnamentBomb,
        }));
        assert_eq!(
            sim.projectile.as_ref().unwrap().ammo,
            AmmoKind::Snowball,
            "should fall back to Snowball once bombs are depleted"
        );

        // Verify wind deflects identical shots on calm Fort 1 vs headwind Fort 4
        let cmd = LaunchCommand {
            angle_rad: 42.0_f32.to_radians(),
            power: 0.65,
            ammo: AmmoKind::Snowball,
        };
        let mut calm = SiegeSim::new(1);
        calm.load_fort(FortId::GingerbreadGate);
        calm.blocks.clear();
        calm.elves.clear();
        calm.fire(cmd);

        let mut windy = SiegeSim::new(1);
        windy.load_fort(FortId::CandyCitadel);
        windy.blocks.clear();
        windy.elves.clear();
        windy.fire(cmd);

        for _ in 0..180 {
            calm.step(1.0 / 120.0);
            windy.step(1.0 / 120.0);
        }
        let cx = calm.projectile.as_ref().unwrap().pos.x;
        let wx = windy.projectile.as_ref().unwrap().pos.x;
        assert!(
            wx < cx - 0.8,
            "expected headwind on Candy Citadel ({wx:.2}) to push snowball shorter than calm ({cx:.2})"
        );
    }

    #[test]
    fn armored_captain_helmet_absorbs_first_moderate_hit() {
        let mut sim = SiegeSim::new(5);
        sim.load_fort(FortId::FrostingTower);
        let cap_idx = sim
            .elves
            .iter()
            .position(|e| e.kind == ElfKind::ArmoredCaptain)
            .expect("FrostingTower should have an ArmoredCaptain");
        assert!(sim.elves[cap_idx].helmet_intact);

        // First moderate hit pops helmet without instant KO
        sim.damage_elf(cap_idx, 18.0, Vec2::ZERO, 0.0, false);
        assert!(!sim.elves[cap_idx].helmet_intact);
        assert!(!sim.elves[cap_idx].knocked);
        let events = sim.drain_events();
        assert!(events.iter().any(|e| matches!(e, SiegeEvent::HelmetPopped { .. })));

        // Follow-up heavy hit knocks the unhelmeted captain out!
        sim.damage_elf(cap_idx, 50.0, Vec2::ZERO, 0.0, false);
        assert!(sim.elves[cap_idx].knocked);
    }

    #[test]
    fn partial_trajectory_preview_is_intentionally_short() {
        let cmd = LaunchCommand {
            angle_rad: 42.0_f32.to_radians(),
            power: 0.65,
            ammo: AmmoKind::Snowball,
        };
        let pts = SiegeSim::predict_trajectory_partial(cmd, 14);
        assert!(pts.len() >= 6);
        let end_x = pts.last().unwrap().x;
        assert!(
            end_x < 4.5,
            "partial trajectory preview should stop well before the fort (x={end_x:.2})"
        );
    }

    #[test]
    fn ornament_kegs_detonate_in_delayed_chain_reaction() {
        let mut sim = SiegeSim::new(11);
        sim.blocks = vec![
            BlockBody::from_spec(
                0,
                BlockSpec {
                    x: 0.0,
                    y: 0.4,
                    w: 0.68,
                    h: 0.78,
                    material: BlockMaterial::OrnamentKeg,
                },
            ),
            BlockBody::from_spec(
                1,
                BlockSpec {
                    x: 2.0,
                    y: 0.4,
                    w: 0.68,
                    h: 0.78,
                    material: BlockMaterial::OrnamentKeg,
                },
            ),
        ];
        sim.elves.clear();
        // Trigger keg 0 directly
        sim.blocks[0].hp = -1.0;

        let mut primed_count = 0usize;
        let mut explosion_ticks: Vec<usize> = Vec::new();
        for tick in 0..90 {
            sim.step(1.0 / 120.0);
            for ev in sim.drain_events() {
                match ev {
                    SiegeEvent::KegPrimed { .. } => primed_count += 1,
                    SiegeEvent::Explosion { .. } => explosion_ticks.push(tick),
                    _ => {}
                }
            }
        }

        assert_eq!(primed_count, 2, "both kegs should prime sequentially");
        assert_eq!(explosion_ticks.len(), 2, "both kegs should detonate");
        assert!(
            explosion_ticks[1] > explosion_ticks[0] + 6,
            "second keg should detonate after a fuse delay, ticks={explosion_ticks:?}"
        );
    }

    #[test]
    fn falling_fruitcake_stone_crushes_brittle_ice_below() {
        let mut sim = SiegeSim::new(12);
        sim.blocks = vec![
            BlockBody::from_spec(
                0,
                BlockSpec {
                    x: 0.0,
                    y: 0.4,
                    w: 0.55,
                    h: 0.8,
                    material: BlockMaterial::Ice,
                },
            ),
            BlockBody::from_spec(
                1,
                BlockSpec {
                    x: 0.0,
                    y: 3.4,
                    w: 1.2,
                    h: 0.8,
                    material: BlockMaterial::FruitcakeStone,
                },
            ),
        ];
        sim.elves.clear();
        sim.wake_all();

        for _ in 0..180 {
            sim.step(1.0 / 120.0);
        }

        assert!(
            sim.blocks[0].destroyed,
            "falling heavy FruitcakeStone should crush/shatter the Ice block below, hp={:.1}",
            sim.blocks[0].hp
        );
        assert!(
            !sim.blocks[1].destroyed,
            "heavy FruitcakeStone should survive crushing Ice"
        );
    }

    #[test]
    fn marshmallow_bounces_snowball_backwards_for_bank_shots() {
        let mut sim = SiegeSim::new(13);
        sim.blocks = vec![BlockBody::from_spec(
            0,
            BlockSpec {
                x: 0.0,
                y: 1.2,
                w: 0.8,
                h: 2.4,
                material: BlockMaterial::Marshmallow,
            },
        )];
        sim.blocks[0].mass = 50.0;
        sim.blocks[0].inv_mass = 1.0 / 50.0;
        sim.blocks[0].inv_inertia = 0.01;
        sim.elves.clear();
        sim.projectile = Some(Projectile {
            pos: Vec2::new(-1.0, 1.2),
            vel: Vec2::new(10.0, 0.0),
            ..Projectile::from_launch(LaunchCommand {
                angle_rad: 0.0,
                power: 0.5,
                ammo: AmmoKind::Snowball,
            })
        });
        sim.phase = SiegePhase::InFlight;

        for _ in 0..24 {
            sim.step(1.0 / 120.0);
        }
        let vx = sim.projectile.as_ref().unwrap().vel.x;
        assert!(
            vx < -4.0,
            "snowball should rebound sharply off marshmallow wall, got vx={vx:.2}"
        );
    }

    #[test]
    fn real_siege_shots_demolish_gingerbread_gate_and_trigger_keg() {
        let mut sim = SiegeSim::new(77);
        sim.load_fort(FortId::GingerbreadGate);
        assert!(sim.fire(LaunchCommand {
            angle_rad: 33.0_f32.to_radians(),
            power: 0.64,
            ammo: AmmoKind::OrnamentBomb,
        }));

        let mut saw_explosion = false;
        let mut saw_broken = false;
        for _ in 0..900 {
            sim.step(1.0 / 120.0);
            for ev in sim.drain_events() {
                match ev {
                    SiegeEvent::Explosion { .. } => saw_explosion = true,
                    SiegeEvent::BlockBroken { .. } => saw_broken = true,
                    _ => {}
                }
            }
            if matches!(
                sim.phase,
                SiegePhase::Aiming | SiegePhase::Victory | SiegePhase::OutOfAmmo
            ) {
                break;
            }
        }
        assert!(saw_explosion, "expected bomb/keg explosion on Gingerbread Gate");
        assert!(saw_broken, "expected fort blocks to break");
        assert!(
            sim.remaining_elves() < sim.elves.len(),
            "expected at least one elf knocked out"
        );
        assert_eq!(sim.bombs_left, 0, "expected Fort 1's single bomb to be spent");
    }

    #[test]
    fn elf_capsule_headshot_flips_backwards_and_settles_flat_on_snow() {
        let mut sim = SiegeSim::new(21);
        sim.blocks.clear();
        sim.elves = vec![ElfTarget {
            id: 0,
            name: "Crumb",
            archetype: 0,
            kind: ElfKind::Scout,
            helmet_intact: false,
            hp: 26.0,
            max_hp: 26.0,
            home_pos: Vec2::new(2.0, ELF_COM_Y),
            pos: Vec2::new(2.0, ELF_COM_Y),
            vel: Vec2::ZERO,
            angle: 0.0,
            ang_vel: 0.0,
            radius: ELF_RADIUS,
            knocked: false,
            awake: false,
            grounded: true,
            sleep_timer: 0.0,
            wobbled_notified: false,
            ko_time: 0.0,
            idle_phase: 0.0,
        }];
        // Aim snowball right at the elf's head (`y = ELF_COM_Y + ELF_HEAD_LOCAL_Y`)
        sim.projectile = Some(Projectile {
            pos: Vec2::new(1.0, ELF_COM_Y + ELF_HEAD_LOCAL_Y),
            vel: Vec2::new(12.0, 0.0),
            ..Projectile::from_launch(LaunchCommand {
                angle_rad: 0.0,
                power: 0.5,
                ammo: AmmoKind::Snowball,
            })
        });
        sim.phase = SiegePhase::InFlight;

        let mut min_ang_vel = 0.0_f32;
        for _ in 0..420 {
            sim.step(1.0 / 120.0);
            min_ang_vel = min_ang_vel.min(sim.elves[0].ang_vel);
        }
        let elf = &sim.elves[0];
        assert!(elf.knocked, "direct snowball headshot should KO Scout elf");
        assert!(
            min_ang_vel < -4.0,
            "headshot should produce strong backward rotational torque, got min_ang_vel={min_ang_vel:.2}"
        );
        // After tumbling onto the snow, both capsule ends rest on y=0 so COM sits near ELF_RADIUS!
        assert!(
            elf.pos.y >= ELF_RADIUS - 0.03 && elf.pos.y <= ELF_RADIUS + 0.10,
            "fallen capsule elf should settle flat on the snow (y={:.3}, radius={ELF_RADIUS})",
            elf.pos.y
        );
    }

    #[test]
    fn elf_gentle_wobble_recovers_via_boot_balance() {
        let mut sim = SiegeSim::new(22);
        sim.blocks.clear();
        sim.elves = vec![ElfTarget {
            id: 0,
            name: "Tinsel",
            archetype: 1,
            kind: ElfKind::Scout,
            helmet_intact: false,
            hp: 26.0,
            max_hp: 26.0,
            home_pos: Vec2::new(0.0, ELF_COM_Y),
            pos: Vec2::new(0.0, ELF_COM_Y),
            vel: Vec2::ZERO,
            angle: 0.28,
            ang_vel: 0.4,
            radius: ELF_RADIUS,
            knocked: false,
            awake: true,
            grounded: true,
            sleep_timer: 0.0,
            wobbled_notified: false,
            ko_time: 0.0,
            idle_phase: 0.0,
        }];

        for _ in 0..240 {
            sim.step(1.0 / 120.0);
        }
        assert!(
            !sim.elves[0].knocked && sim.elves[0].angle.abs() < 0.08,
            "mildly tilted elf should recover upright via boot balance, got angle={:.3}",
            sim.elves[0].angle
        );
    }

    #[test]
    fn forts_vary_distance_from_catapult_and_all_are_reachable_under_wind() {
        let mut min_dist = f32::MAX;
        let mut max_dist = 0.0_f32;
        let mut max_blocks = 0usize;

        for fort in FortId::ALL {
            let mut sim = SiegeSim::new(33);
            sim.load_fort(fort);
            let dist = sim.fort_distance();
            min_dist = min_dist.min(dist);
            max_dist = max_dist.max(dist);
            max_blocks = max_blocks.max(sim.blocks.len());

            // Verify a full-power 44° snowball in this fort's actual wind reaches past the rear wall!
            let target_x = sim.fort_max_x;
            sim.blocks.clear();
            sim.elves.clear();
            sim.fire(LaunchCommand {
                angle_rad: 44.0_f32.to_radians(),
                power: 0.98,
                ammo: AmmoKind::Snowball,
            });
            let mut max_air_x = LAUNCH_ORIGIN.x;
            for _ in 0..480 {
                sim.step(1.0 / 120.0);
                if let Some(p) = &sim.projectile {
                    if p.pos.y > 0.6 {
                        max_air_x = max_air_x.max(p.pos.x);
                    }
                    if p.impacted {
                        break;
                    }
                }
            }
            assert!(
                max_air_x >= target_x - 0.5,
                "fort {fort:?} rear wall at x={target_x:.1} unreachable under wind {:.2} (reached {max_air_x:.1})",
                fort.base_wind_x()
            );
        }

        assert!(
            max_dist - min_dist > 12.0,
            "expected fort distances to vary by >12m across levels, got min={min_dist:.1} max={max_dist:.1}"
        );
        assert!(
            max_blocks >= 28,
            "expected large forts with 28+ blocks, got max={max_blocks}"
        );
    }

    #[test]
    fn trajectory_guide_grows_dramatically_with_power() {
        let low = SiegeSim::predict_trajectory_guide(
            LaunchCommand {
                angle_rad: 38.0_f32.to_radians(),
                power: 0.22,
                ammo: AmmoKind::Snowball,
            },
            true,
            24,
        );
        let high = SiegeSim::predict_trajectory_guide(
            LaunchCommand {
                angle_rad: 38.0_f32.to_radians(),
                power: 0.96,
                ammo: AmmoKind::Snowball,
            },
            true,
            24,
        );
        let low_span = low.last().unwrap().x - low.first().unwrap().x;
        let high_span = high.last().unwrap().x - high.first().unwrap().x;
        assert!(
            high_span > low_span * 2.4,
            "high-power trajectory line ({high_span:.2}m) should stretch >2.4x further than low-power ({low_span:.2}m)"
        );
    }
}


